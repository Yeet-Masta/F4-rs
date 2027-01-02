//! What wins if there are several effects, on which bones models sit, and effects that end by themselves.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ffi::c_void,
    sync::Mutex,
};

use f4_core::{
    maths::{Sphere, Transform},
    name::Name,
    random::Random,
};
use f4_formats::nif::{Link as Place, Nif};
use f4_forms::{Link, effect::Precipitation, shader::EffectShader};
use f4_oracle::{
    data::{archives, path_of},
    game::Game,
    scenes::SceneObject,
    shading::Memory,
};
use f4_scene::{
    effects::{
        Effect, Effects, Numbers, People,
        attach::{Found, seats},
        burst::{downwards, flying, gravities},
        cover::{self, Cover, can_have_several},
        falling::Showers,
        ground::{self, Bones},
        lead::{Hold, Lead},
        model::Model,
        pieces::{self, Part},
        weapon::{Hand, Root, Weapons, extent},
    },
    temporary::{blood::BloodSettings, ground::Bend},
};
use glam::{Mat3, Vec3};

use crate::{
    PEOPLE, Person, at, game,
    leads::{ask, compare, magic, their},
    nothing,
    places::{self, Node},
    replace_all,
};

/// What `AddTempEffect` and `AddChild` got last, and other things that the game gives to functions that are not there.
static GIVEN: Mutex<Vec<usize>> = Mutex::new(Vec::new());
unsafe extern "win64" fn take_second(_: usize, given: usize) -> usize {
    GIVEN.lock().unwrap().push(given);
    0
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn other_leads_match() {
    const PLAYER: usize = 0x1_45aa_4388;
    const SKY_CONTROLLER: usize = 0x1_42cb_fbb8;
    let mut game = game();
    let forms = magic(&mut game);
    static WEATHER: Mutex<(usize, bool, usize)> = Mutex::new((0, false, 0));
    unsafe extern "win64" fn art_of_weather() -> usize {
        WEATHER.lock().unwrap().0
    }
    unsafe extern "win64" fn turns_with_camera() -> bool {
        WEATHER.lock().unwrap().1
    }
    unsafe extern "win64" fn effect_of_magic(_: usize) -> usize {
        WEATHER.lock().unwrap().2
    }
    let functions = [
        (0x1_4065_55b0, art_of_weather as *const c_void),
        (0x1_4065_55e0, turns_with_camera as _),
        // `MagicItem::GetAVEffect`.
        (0x1_4007_8040, effect_of_magic as _),
    ];
    // SAFETY: the signatures are the same, or arguments are not used.
    unsafe { replace_all(&mut game, &functions) };
    let people = [Person::new(), Person::new()];
    let [target, facing] = [&people[0], &people[1]].map(|person| person.0.address());
    *PEOPLE.lock().unwrap() = vec![target, facing];
    // SAFETY: the global is the address of the player.
    unsafe { game.global::<usize>(PLAYER).write(target) };
    for (number, form) in forms.art_objects.iter().enumerate() {
        let art = Link::new(form.id);
        let has_facing = number % 2 == 0;
        let turns = number % 3 == 0;
        let (own, camera, mut sky) = (Memory::new(), Memory::new(), Memory::new());
        // SAFETY: the signatures of both constructors, for objects that are large enough.
        unsafe {
            let make = game.function::<unsafe extern "win64" fn(usize, usize, usize, usize, usize)>(0x1_401c_7580);
            make(own.address(), target, their(Some(art)), if has_facing { facing } else { 0 }, 0);
            let make = game.function::<unsafe extern "win64" fn(usize, usize, bool)>(0x1_40c7_d5a0);
            make(camera.address(), their(Some(art)), turns);
        }
        let ours = Lead { art: Some(art), ..Lead::own(Some(target), has_facing.then_some(facing), false) };
        compare(&game, own.address(), &ours, form.id);
        compare(&game, camera.address(), &Lead::on_camera(target, art, turns), form.id);
        *WEATHER.lock().unwrap() = (their(Some(art)), turns, 0);
        sky.set(0, SKY_CONTROLLER);
        compare(&game, sky.address(), &Lead::of_weather(target, Some(art), turns), form.id);
    }
    for form in &forms.magic_effects {
        WEATHER.lock().unwrap().2 = their(Some(Link::<f4_forms::magic::MagicEffect>::new(form.id)));
        let weapon = Memory::new();
        // SAFETY: the signature of the constructor, for an object that is large enough.
        unsafe {
            let make = game.function::<unsafe extern "win64" fn(usize, usize, usize, usize)>(0x1_40c7_dcd0);
            make(weapon.address(), 0, target, 0);
        }
        compare(&game, weapon.address(), &Lead::of_weapon(&form.data, target, forms), form.id);
    }
    // SAFETY: as above.
    unsafe { game.global::<usize>(PLAYER).write(0) };
}

/// Who allows several glows at once, and the records of glows.
struct Races<'a>(&'a [bool], &'a f4_forms::Forms);

impl People<usize> for Races<'_> {
    fn can_have_several(&self, who: usize) -> bool {
        self.0[who]
    }

    fn shader(&self, shader: Link<EffectShader>) -> &EffectShader {
        &self.1.get(shader).unwrap().data
    }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn the_same_effects_cover_others() {
    /// The functions of `ProcessLists` and its list of effects on people.
    const ADD: usize = 0x1_40f1_1390;
    const REMOVE: usize = 0x1_40f1_14a0;
    const FINISH_SHADER: usize = 0x1_40f0_e060;
    const FINISH_MODEL: usize = 0x1_40f0_e180;
    const LEAVE_CELL: usize = 0x1_40f0_d960;
    const LIST: usize = 0x118;
    /// The tables of both kinds of effects.
    const SHADER: usize = 0x1_42d3_2050 - 0x178;
    const MODEL: usize = 0x1_42d3_06f8;
    let mut game = game();
    let forms = magic(&mut game);
    let functions = [
        // `RemoveAllDecalsFromCell` and `DeferredDeleter::Add`.
        (0x1_4018_1ee0, nothing as *const c_void),
        (0x1_40d2_4370, nothing as _),
        // `Detach`, which would ask for more of an effect.
        (0x1_40c7_c020, nothing as _),
    ];
    // SAFETY: arguments are not used.
    unsafe { replace_all(&mut game, &functions) };
    let mut random = Random::new(17);
    let shaders: Vec<_> = forms.effect_shaders.iter().map(|form| Link::<EffectShader>::new(form.id)).collect();
    let arts: Vec<_> = forms.art_objects.iter().map(|form| Link::new(form.id)).collect();
    let [mut covered, mut finished, mut left] = [0; 3];
    let shown = Memory::new();
    for round in 0..300 {
        let mut people: Vec<_> = (0..3).map(|_| Person::new()).collect();
        let races: Vec<_> = (0..3).map(|_| random.below(3) == 0).collect();
        let mut race = [Memory::new(), Memory::new()];
        let numbers = f4_forms::race::RaceNumbers { flags: 1 << 29, ..Default::default() };
        assert!(can_have_several(&numbers));
        race[1].set(0x1a0, numbers.flags);
        for (person, &several) in people.iter_mut().zip(&races) {
            person.0.set(Person::KIND, Person::ACTOR);
            person.0.set(0x418, race[usize::from(several)].address());
        }
        *PEOPLE.lock().unwrap() = people.iter().map(|person| person.0.address()).collect();
        let races = Races(&races, forms);
        let lists = Memory::new();
        let mut ours = Effects::<usize, usize, u8>::default();
        let mut numbers = Numbers::default();
        let mut theirs = Vec::new();
        let few = [(); 3].map(|()| random.below(shaders.len() as u32) as usize);
        for _ in 0..40 {
            let who = random.below(3) as usize;
            let cell = random.below(3) as u8 + 1;
            let shader = shaders[few[random.below(3) as usize]];
            let art = arts[few[random.below(3) as usize] % arts.len()];
            match random.below(10) {
                0..5 => {
                    let is_glow = random.below(3) != 0;
                    let is_on_weapon = random.below(5) == 0;
                    let hold = if is_on_weapon { Hold::Weapon } else { Hold::Body };
                    let lead = Lead { hold, ends_with_cell: random.below(2) == 0, ..Lead::own(Some(who), None, false) };
                    let mut controller = Memory::new();
                    let mut functions = vec![nothing as *const () as usize; 0x40];
                    functions[22] = if lead.ends_with_cell { yes as *const () as usize } else { functions[0] };
                    controller.set(0, Box::leak(functions.into_boxed_slice()).as_ptr());
                    let mut effect = Memory::new();
                    effect.set(0, if is_glow { SHADER } else { MODEL });
                    effect.set(8, 1000u32);
                    effect.set(0x10, -1.0f32);
                    effect.set(0x18, usize::from(cell));
                    effect.set(0x30, controller.address());
                    effect.set(0x38, who as u32 + 1);
                    // Only what was seen once has the data of a glow.
                    let has_begun = random.below(5) != 0;
                    let our_effect = if is_glow {
                        effect.set(0xf0, their(Some(shader)));
                        effect.set(0xf8, if has_begun { shown.address() } else { 0 });
                        effect.set(0x118, if is_on_weapon { 0x40u32 } else { 0 });
                        let mut cover = Cover::new(lead, (shader, races.shader(shader)), None);
                        cover.flags.set(cover::Flags::STARTED, has_begun);
                        Effect::Cover(cover)
                    } else {
                        effect.set(0xb8, their(Some(art)));
                        Effect::Model(Model::new(Lead { art: Some(art), ..lead }, None, false))
                    };
                    // SAFETY: the signature of `AddTempEffectNow`.
                    unsafe {
                        game.function::<unsafe extern "win64" fn(usize, usize)>(ADD)(lists.address(), effect.address());
                    };
                    let number = numbers.take();
                    ours.add(number, our_effect, Some(cell), &races);
                    theirs.push((number, effect, controller));
                }
                5..7 if !theirs.is_empty() => {
                    let place = random.below(theirs.len() as u32) as usize;
                    let (number, effect, _) = theirs.remove(place);
                    // SAFETY: the signature of `RemoveTempEffect`.
                    unsafe {
                        let remove = game.function::<unsafe extern "win64" fn(usize, usize)>(REMOVE);
                        remove(lists.address(), effect.address());
                    }
                    assert!(ours.remove(number, &races).is_some());
                }
                7 => {
                    // SAFETY: the signature of both functions.
                    unsafe {
                        let person = people[who].0.address();
                        type Finish = unsafe extern "win64" fn(usize, usize, usize);
                        game.function::<Finish>(FINISH_SHADER)(lists.address(), person, their(Some(shader)));
                        game.function::<Finish>(FINISH_MODEL)(lists.address(), person, their(Some(art)));
                    }
                    ours.finish_shader(who, shader);
                    ours.finish_art(who, art);
                }
                8 => {
                    // SAFETY: the signature of `RemoveTempEffectsForCell`.
                    unsafe {
                        let leave = game.function::<unsafe extern "win64" fn(usize, usize)>(LEAVE_CELL);
                        leave(lists.address(), cell.into());
                    }
                    let gone = ours.leave_cell(cell);
                    left += gone.len();
                    theirs.retain(|(number, ..)| gone.iter().all(|(other, _)| other != number));
                }
                _ => {}
            }
            // Their list has the same effects. Its order changes when some leave.
            let (items, count): (usize, u32) = (lists.get(LIST), lists.get(LIST + 0x10));
            let mut listed: Vec<usize> = (0..count as usize).map(|place| at(items, 8 * place)).collect();
            let mut kept: Vec<_> = theirs.iter().map(|(_, effect, _)| effect.address()).collect();
            listed.sort_unstable();
            kept.sort_unstable();
            assert_eq!(listed, kept, "round {round}");
            assert_eq!(ours.iter().count(), kept.len());
            for (number, effect, _) in &theirs {
                let is_over = effect.get::<bool>(0x40);
                finished += usize::from(is_over);
                match ours.get(*number).unwrap() {
                    Effect::Cover(cover) => {
                        let times = cover.glow.times();
                        assert_eq!(times.covered_by, effect.get::<u32>(0x11c), "round {round}, {number:?}");
                        assert_eq!(times.is_over, is_over);
                        covered += times.covered_by as usize;
                    }
                    Effect::Model(model) => assert_eq!(model.clock.is_over, is_over),
                }
            }
        }
    }
    println!("{covered} times covered, {finished} times finished, {left} left with their cell");
    assert!(covered > 500 && finished > 100 && left > 100);
}

unsafe extern "win64" fn yes() -> bool {
    true
}

fn is_scene(class: &str) -> bool {
    matches!(class, "NiNode" | "BSFadeNode" | "NiStringsExtraData" | "BSTriShape")
}

/// The meshes of the owner that are `wanted` by their path, with what `choose` makes of each.
fn meshes(wanted: impl Fn(&str) -> bool, choose: impl Fn(&str, &[u8])) {
    let archive = archives().into_iter().find(|(path, _)| path.ends_with("Fallout4 - Meshes.ba2")).unwrap().1;
    for entry in archive.entries() {
        let path = path_of(entry).to_ascii_lowercase();
        if path.ends_with(".nif") && wanted(&path) {
            choose(&path, &archive.read(entry).unwrap());
        }
    }
}

fn is_effect(path: &str) -> bool {
    path.starts_with("meshes\\effects\\")
}

/// The nodes and shapes of a mesh in the same order as [`SceneObject::all`] has them.
fn in_order(mesh: &Nif, wanted: impl Fn(&str) -> bool) -> Vec<Place> {
    fn visit(mesh: &Nif, place: Place, wanted: &impl Fn(&str) -> bool, all: &mut Vec<Place>) {
        let Some(block) = mesh.get(place).filter(|block| wanted(block.kind())) else { return };
        all.push(place);
        for &child in block.node().map(|node| node.children.as_slice()).unwrap_or_default() {
            visit(mesh, child, wanted, all);
        }
    }
    let mut all = Vec::new();
    visit(mesh, mesh.roots[0], &wanted, &mut all);
    all
}

#[test]
#[ignore = "needs the game's executable, plugins and meshes"]
fn models_sit_on_the_same_bones() {
    const ATTACH: usize = 0x1_4017_1470;
    const START: usize = 0x1_4017_13f0;
    let mut game = game();
    let functions = [
        // `AddLightsAndAddonNodes`, `GetNiControllerManager` and `InvalidateRenderPasses`.
        (0x1_4017_1610, nothing as *const c_void),
        (0x1_41c0_f840, no_manager as _),
    ];
    // SAFETY: the signatures are the same, or arguments are not used.
    unsafe { replace_all(&mut game, &functions) };
    // SAFETY: the signature of `InitSDM`, which makes the techniques known.
    unsafe { game.function::<unsafe extern "win64" fn()>(START)() };
    let paths = magic(&mut game).art_objects.iter().filter_map(|form| form.data.model.model.path.as_ref());
    let paths: HashSet<_> = paths.map(|path| format!("meshes\\{}", path.to_ascii_lowercase())).collect();
    let counts = RefCell::new([0; 3]);
    meshes(
        |path| paths.contains(path),
        |path, file| {
            if !file.windows(7).any(|bytes| bytes == b"AttachT") {
                return;
            }
            let mesh = Nif::read(file).unwrap();
            // A body that has every second bone that the mesh asks for, and a root.
            let wanted: Vec<_> = {
                let names = RefCell::new(Vec::new());
                seats(
                    &mesh,
                    |name| {
                        names.borrow_mut().push(name.to_string());
                        Found::Node
                    },
                    |_| None,
                );
                names.into_inner()
            };
            let has = |place: usize| place % 2 == 0;
            let bones: Vec<_> =
                wanted.iter().enumerate().filter(|(place, _)| has(*place)).map(|(_, name)| name.clone()).collect();
            let body = body(&game, &bones);
            let model = game.load_scene(file.to_vec(), is_scene);
            let theirs_all = model.all();
            let ours_all = in_order(&mesh, is_scene);
            assert_eq!(theirs_all.len(), ours_all.len(), "{path}");
            let mut input = Memory::new();
            input.set(0x08, body.address());
            input.set(0x10, model.address());
            // SAFETY: the signature of `AttachItem`, whose empty text is a null pointer.
            unsafe { game.function::<unsafe extern "win64" fn(usize) -> bool>(ATTACH)(input.address()) };
            let find = |name: &Name| {
                if bones.iter().any(|bone| *name == Name::new(bone)) { Found::Node } else { Found::Nothing }
            };
            let ours = seats(&mesh, find, |_| None);
            let addresses: HashMap<_, _> = ours_all
                .iter()
                .copied()
                .zip(theirs_all.iter().copied())
                .map(|(ours, theirs)| (ours.0, theirs))
                .collect();
            // Parts whose bone is not there hang on the root of the body, and what has no seat stays in the model.
            for &child in &mesh.get(mesh.roots[0]).unwrap().node().unwrap().children {
                let Some(node) = addresses.get(&child.0) else { continue };
                // SAFETY: everything with a place has its parent there.
                let stays = unsafe { node.get::<usize>(0x28) } == model.address();
                assert_eq!(stays, ours.iter().all(|seat| seat.node != child), "{path}");
            }
            for (place, seat) in ours.iter().enumerate() {
                // The root of a model goes along only if something is left of it.
                let node = addresses[&seat.node.0];
                // SAFETY: everything with a place has its parent there.
                let parent: usize = unsafe { node.get(0x28) };
                // SAFETY: every node has the number of its children there.
                if place + 1 == ours.len() && parent == 0 && unsafe { node.get::<u16>(0x134) } == 0 {
                    continue;
                }
                let bone = seat.bone.as_ref().map(|bone| bone.to_string());
                let expected = body
                    .all()
                    .into_iter()
                    .find(|node| bone.as_ref().is_some_and(|bone| node.name().eq_ignore_ascii_case(bone)));
                assert_eq!(parent, expected.unwrap_or(body).address(), "{path}: {seat:?}");
                // SAFETY: as above, for its place.
                let (x, y, z): (f32, f32, f32) = unsafe { (node.get(0x60), node.get(0x64), node.get(0x68)) };
                let own = mesh.get(seat.node).unwrap().placed().unwrap().transform.translation;
                assert_eq!(Vec3::new(x, y, z), if seat.sits_exactly { Vec3::ZERO } else { own }, "{path}: {seat:?}");
                let mut counts = counts.borrow_mut();
                counts[0] += 1;
                counts[1] += u32::from(seat.sits_exactly);
                counts[2] += u32::from(seat.bone.is_some());
            }
        },
    );
    let counts = counts.into_inner();
    println!("{} seats, {} of parts, {} on bones", counts[0], counts[1], counts[2]);
    assert!(counts.iter().all(|&count| count > 20));
}

unsafe extern "win64" fn no_manager(_: usize) -> usize {
    0
}

/// A scene of the game with a root and nodes of these names below it.
fn body<'a>(game: &'a Game, names: &[String]) -> SceneObject<'a> {
    let mut data = b"Gamebryo File Format, Version 20.2.0.7\n\x07\0\x02\x14\x01\x0c\0\0\0".to_vec();
    let number = |data: &mut Vec<u8>, number: usize| data.extend((number as u32).to_le_bytes());
    let count = names.len() + 1;
    number(&mut data, count);
    number(&mut data, 130);
    data.extend([0; 4]);
    data.extend(1u16.to_le_bytes());
    number(&mut data, 6);
    data.extend(b"NiNode");
    data.extend(vec![0; 2 * count]);
    let node = |name: usize, children: &[usize]| {
        let mut node = Vec::new();
        number(&mut node, name);
        number(&mut node, 0);
        node.extend([0xff; 4]);
        number(&mut node, 14);
        let transform = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0];
        node.extend(transform.iter().flat_map(|number| number.to_le_bytes()));
        node.extend([0xff; 4]);
        number(&mut node, children.len());
        children.iter().for_each(|&child| number(&mut node, child));
        node
    };
    let nodes: Vec<_> = (0..count)
        .map(|place| node(place, &if place == 0 { (1..count).collect::<Vec<_>>() } else { Vec::new() }))
        .collect();
    nodes.iter().for_each(|node| number(&mut data, node.len()));
    number(&mut data, count);
    number(&mut data, names.iter().map(String::len).max().unwrap_or(0).max(4));
    for name in std::iter::once("Root").chain(names.iter().map(String::as_str)) {
        number(&mut data, name.len());
        data.extend(name.as_bytes());
    }
    number(&mut data, 0);
    nodes.iter().for_each(|node| data.extend(node));
    number(&mut data, 1);
    number(&mut data, 0);
    game.load_scene(data, |_| true)
}

static ANGLE: Mutex<f32> = Mutex::new(0.0);
unsafe extern "win64" fn angle() -> f32 {
    *ANGLE.lock().unwrap()
}
static SPAWNED: Mutex<Option<Mat3>> = Mutex::new(None);
unsafe extern "win64" fn spawn(_: usize, _: f32, _: usize, rotation: usize) -> usize {
    *SPAWNED.lock().unwrap() = Some(Mat3::from_cols(at(rotation, 0), at(rotation, 0x10), at(rotation, 0x20)));
    0
}

#[test]
#[ignore = "needs the game's executable"]
fn bursts_fly_into_the_same_direction() {
    const SPAWN: usize = 0x1_4073_4560;
    let mut game = game();
    let functions = [(0x1_41b1_2f80, angle as *const c_void), (0x1_4073_4770, spawn as _)];
    // SAFETY: the signatures are the same as far as they are used.
    unsafe { replace_all(&mut game, &functions) };
    let mut random = Random::new(19);
    for seed in 1..5000 {
        *ANGLE.lock().unwrap() = Random::new(seed).angle();
        let direction = places::place(&mut random).rotation.x_axis * random.between(0.1, 5.0);
        let place = Vec3::new(1.0, 2.0, 3.0);
        // SAFETY: the signature of `Spawn` with a direction.
        unsafe {
            type Spawn =
                unsafe extern "win64" fn(usize, f32, usize, *const Vec3, *const Vec3, f32, u32, usize) -> usize;
            game.function::<Spawn>(SPAWN)(0, 1.0, 0, &raw const direction, &raw const place, 1.0, 0, 0);
        }
        let ours = flying(direction, place, 1.0, &mut Random::new(seed)).rotation;
        let theirs = SPAWNED.lock().unwrap().take().unwrap();
        assert!(ours.abs_diff_eq(theirs, 1e-5), "{ours} instead of {theirs}");
    }
}

#[test]
#[ignore = "needs the game's executable and meshes"]
fn particles_fall_down_as_in_the_game() {
    const RESET_GRAVITY: usize = 0x1_4073_54c0;
    let wanted = |class: &str| {
        const OTHERS: [&str; 13] = [
            "NiNode",
            "NiParticleSystem",
            "BSWindModifier",
            "BSPSysLODModifier",
            "BSPSysScaleModifier",
            "BSPSysSimpleColorModifier",
            "BSPSysSubTexModifier",
            "NiMultiTargetTransformController",
            "NiTransformController",
            "NiTransformInterpolator",
            "NiVisController",
            "NiFloatInterpolator",
            "NiBoolInterpolator",
        ];
        class.starts_with("NiPSys") || OTHERS.contains(&class)
    };
    let game = game();
    let random = RefCell::new(Random::new(23));
    let count = RefCell::new(0);
    meshes(
        |path| path.contains("fx") || is_effect(path),
        |path, file| {
            // A sample, as loading takes its time.
            if *count.borrow() >= 300 || !file.windows(21).any(|bytes| bytes == b"NiPSysGravityModifier") {
                return;
            }
            let mesh = Nif::read(file).unwrap();
            let has_others = |block: &f4_formats::nif::Block| {
                let leads_on = block.controller().is_some_and(|controller| controller.next.0.is_some());
                (block.modifier().is_some() || leads_on || block.node().is_some()) && !wanted(block.kind())
            };
            if mesh.blocks.iter().any(has_others) || !wanted(mesh.get(mesh.roots[0]).unwrap().kind()) {
                return;
            }
            let scene = game.load_scene(file.to_vec(), wanted);
            scene.place(&places::place(&mut random.borrow_mut()));
            scene.update(None);
            // SAFETY: the signature of `ResetGravity`.
            unsafe { game.function::<unsafe extern "win64" fn(usize)>(RESET_GRAVITY)(scene.address()) };
            let theirs: HashMap<_, _> = in_order(&mesh, wanted).iter().map(|place| place.0).zip(scene.all()).collect();
            let down = gravities(&mesh);
            for (place, theirs) in &theirs {
                // SAFETY: everything with a place has its rotation there, and its parent, which has one in the world.
                let (rotation, parent): ([[f32; 4]; 3], usize) = unsafe { (theirs.get(0x30), theirs.get(0x28)) };
                if !down.contains(&Place(*place)) || parent == 0 {
                    continue;
                }
                let parent = Mat3::from_cols(at(parent, 0x70), at(parent, 0x80), at(parent, 0x90));
                let [x, y, z] = rotation.map(|[x, y, z, _]| Vec3::new(x, y, z));
                let (ours, theirs) = (downwards(parent), Mat3::from_cols(x, y, z));
                assert!(ours.abs_diff_eq(theirs, 1e-5), "{path}: {ours} instead of {theirs}");
                *count.borrow_mut() += 1;
            }
        },
    );
    println!("{} nodes", count.borrow());
    assert!(*count.borrow() > 30);
}

/// What `UpdateShaderGeometry` gets: how dense the rain is.
static DENSITY: Mutex<Option<f32>> = Mutex::new(None);
unsafe extern "win64" fn rain(_: usize, _: usize, _: f32, _: f32, density: f32) {
    *DENSITY.lock().unwrap() = Some(density);
}
unsafe extern "win64" fn sky() -> usize {
    static SKY: [u32; 0x200] = [0; 0x200];
    SKY.as_ptr() as usize
}
unsafe extern "win64" fn take_effect(_: usize, effect: usize) {
    GIVEN.lock().unwrap().push(effect);
    // SAFETY: an effect counts here who has it.
    unsafe { *((effect + 8) as *mut u32) += 1 };
}

#[test]
#[ignore = "needs the game's executable"]
fn rain_appears_and_goes_as_in_the_game() {
    const FADE_IN: usize = 0x1_4073_7430;
    const FADE_OUT: usize = 0x1_4073_7620;
    const UPDATE: usize = 0x1_4073_7300;
    /// `Main::spWorldRoot`, which has the camera.
    const WORLD: usize = 0x1_45aa_4358;
    let mut game = game();
    let functions = [
        // `CreateGeometry`, `KeepVisible`, `Sky::GetInstance`, `UpdateShaderGeometry` and `AddTempEffect`.
        (0x1_4073_7940, nothing as *const c_void),
        (0x1_4073_79b0, nothing as _),
        (0x1_4012_8cb0, sky as _),
        (0x1_4038_f8c0, rain as _),
        (0x1_40f0_d920, take_effect as _),
    ];
    // SAFETY: the signatures are the same as far as they are used.
    unsafe { replace_all(&mut game, &functions) };
    let world = Node::new();
    // SAFETY: the global is the address of the world.
    unsafe { game.global::<usize>(WORLD).write(world.0.address()) };
    let mut random = Random::new(29);
    let (mut ends, mut steps) = (0, 0);
    for round in 0..200u32 {
        GIVEN.lock().unwrap().clear();
        let mut ours = Showers::default();
        // Three records with a list of their values, among them how dense they are.
        let mut records: Vec<_> = (0..3).map(|_| Memory::new()).collect();
        let densities: Vec<_> = (0..3).map(|_| random.between(0.0, 9.0)).collect();
        for (record, density) in records.iter_mut().zip(&densities) {
            record.set(0x20, record.address() + 0x100);
            record.set(0x100 + 0x58, *density);
        }
        let link = |place: usize| Link::<Precipitation>::new(f4_forms::FormId(place as u32 + 1));
        let mut theirs: HashMap<usize, usize> = HashMap::new();
        for step in 0..60 {
            let place = random.below(3) as usize;
            let time = random.between(0.1, 3.0);
            // SAFETY: the signature of both functions and of `Update`.
            unsafe {
                type Fade = unsafe extern "win64" fn(usize, f32);
                match random.below(8) {
                    0 => {
                        GIVEN.lock().unwrap().clear();
                        game.function::<Fade>(FADE_IN)(records[place].address(), time);
                        if let Some(effect) = GIVEN.lock().unwrap().pop() {
                            assert!(theirs.insert(place, effect).is_none());
                        }
                        ours.begin(link(place), time);
                    }
                    1 => {
                        game.function::<Fade>(FADE_OUT)(records[place].address(), time);
                        ours.end(link(place), time);
                    }
                    _ => {}
                }
                let seconds = random.between(0.0, 0.5);
                let seen = ours.update(seconds, |link| densities[link.id.0 as usize - 1]);
                for place in 0..3 {
                    let Some(&effect) = theirs.get(&place) else { continue };
                    *DENSITY.lock().unwrap() = None;
                    let goes_on =
                        game.function::<unsafe extern "win64" fn(usize, f32) -> bool>(UPDATE)(effect, seconds);
                    let found = seen.iter().find(|(other, _)| *other == link(place)).map(|(_, density)| *density);
                    assert_eq!(found, *DENSITY.lock().unwrap(), "round {round}, step {step}");
                    assert_eq!(found.is_some(), goes_on);
                    steps += 1;
                    if !goes_on {
                        // Its destructor takes it out of the table of all.
                        let destroy: usize = at(at(effect, 0), 0);
                        game.function::<unsafe extern "win64" fn(usize, u32)>(destroy)(effect, 0);
                        theirs.remove(&place);
                        ends += 1;
                    }
                }
            }
        }
        for effect in theirs.into_values() {
            // SAFETY: as above.
            unsafe { game.function::<unsafe extern "win64" fn(usize, u32)>(at(at(effect, 0), 0))(effect, 0) };
        }
    }
    // SAFETY: as above.
    unsafe { game.global::<usize>(WORLD).write(0) };
    println!("{steps} steps, {ends} ends");
    assert!(ends > 100);
}

static HAS_COLLISION: Mutex<Vec<usize>> = Mutex::new(Vec::new());
unsafe extern "win64" fn has_collision(node: usize) -> usize {
    usize::from(HAS_COLLISION.lock().unwrap().contains(&node))
}
unsafe extern "win64" fn itself(node: usize) -> usize {
    node
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_part_of_a_piece_falls() {
    const INIT_HAVOK: usize = 0x1_4072_f6c0;
    let mut game = game();
    let functions = [
        // `GetbhkNPCollisionObject`, `GetHavokWorld`, the lock of the world, and `AddObjectsAndMoveController`.
        (0x1_41d7_f370, has_collision as *const c_void),
        (0x1_403b_49a0, itself as _),
        (0x1_41d6_d890, nothing as _),
        (0x1_41d7_0b30, take_second as _),
        (0x1_41d6_d8f0, nothing as _),
        (0x1_41d6_d8b0, nothing as _),
    ];
    // SAFETY: the signatures are the same as far as they are used.
    unsafe { replace_all(&mut game, &functions) };
    for case in 0..(1u32 << 2) * 9 {
        let (fades, root_has) = (case & 1 != 0, case & 2 != 0);
        let children = [case / 4 % 3, case / 12].map(|kind| (kind != 0).then_some(kind == 2));
        let mut nodes = [(); 3].map(|()| Node::new());
        let [first, second] = [nodes[1].0.address(), nodes[2].0.address()];
        let list = [children[0].map_or(0, |_| first), children[1].map_or(0, |_| second)];
        let mut functions = vec![nothing as *const () as usize; 0x80];
        functions[0x20 / 8] = itself as *const () as usize;
        functions[0x30 / 8] = itself as *const () as usize;
        nodes[0].0.set(0, Box::leak(functions.into_boxed_slice()).as_ptr());
        nodes[0].0.set(0x128, list.as_ptr());
        nodes[0].0.set(0x130, [2u16; 3]);
        nodes[0].0.set(0x108, if fades { 1u64 << 14 } else { 0 });
        let root = nodes[0].0.address();
        let has = [(root, root_has), (first, children[0] == Some(true)), (second, children[1] == Some(true))];
        *HAS_COLLISION.lock().unwrap() = has.iter().filter(|(_, has)| *has).map(|(node, _)| *node).collect();
        let mut piece = Memory::new();
        // The table of `BSTempEffectDebris`.
        piece.set(0, 0x1_42cf_d4b0_usize - 0x178);
        let cell = Memory::new();
        piece.set(0x18, cell.address());
        piece.set(0x30, root);
        GIVEN.lock().unwrap().clear();
        // SAFETY: the signature of `InitHavok`.
        unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(INIT_HAVOK)(piece.address(), 0) };
        let model = pieces::Model { fades, has_collision: root_has, children: &children };
        let ours = model.falling_part().map(|part| match part {
            Part::Root => root,
            Part::Child(place) => list[place],
        });
        assert_eq!(ours, GIVEN.lock().unwrap().pop(), "{model:?}");
    }
}

#[test]
#[ignore = "needs the game's executable and meshes"]
fn the_same_bones_bend_with_the_land() {
    const SORT_BONES: usize = 0x1_4073_c9d0;
    let game = game();
    let counts = RefCell::new([0; 2]);
    let wanted = |class: &str| matches!(class, "NiNode" | "BSTriShape" | "BSSkin::Instance" | "BSSkin::BoneData");
    meshes(is_effect, |path, file| {
        if !file.windows(16).any(|bytes| bytes == b"BSSkin::Instance") {
            return;
        }
        let mesh = Nif::read(file).unwrap();
        // The game loads no other shapes here.
        let has_others = mesh.blocks.iter().any(|block| block.shape().is_some() && !wanted(block.kind()));
        if has_others || !mesh.get(mesh.roots[0]).is_some_and(|root| wanted(root.kind())) {
            return;
        }
        let scene = game.load_scene(file.to_vec(), wanted);
        // Two lists of bones, each bone with its rotation and how far it is lifted.
        let lists = [Memory::new(), Memory::new()];
        let functor = [lists[0].address(), lists[1].address()];
        // SAFETY: the signature of the walk through all shapes with an `EffectBoneFunctor`.
        unsafe {
            let sort = game.function::<unsafe extern "win64" fn(usize, *const usize) -> u32>(SORT_BONES);
            sort(scene.address(), functor.as_ptr());
        }
        let names = lists.map(|list| {
            let (items, count): (usize, u32) = (list.get(0), list.get(0x10));
            (0..count as usize)
                .map(|place| name_of(at(items, 0x40 * place + 0x30)).to_ascii_lowercase())
                .collect::<Vec<_>>()
        });
        let Bones { still, carried } = Bones::new(&mesh);
        let ours = [still, carried].map(|bones| {
            let name = |&bone: &Place| mesh.get(bone).unwrap().placed().unwrap().object.name.to_ascii_lowercase();
            bones.iter().map(name).collect::<Vec<_>>()
        });
        ours.iter().zip(counts.borrow_mut().iter_mut()).for_each(|(bones, count)| *count += bones.len());
        assert_eq!(ours, names, "{path}");
    });
    println!("{:?} bones", counts.borrow());
    assert!(counts.borrow()[0] > 50);
}

/// The name of an object of a scene.
fn name_of(object: usize) -> String {
    let name: usize = at(object, 0x10);
    // SAFETY: a name has its text behind its head.
    if name == 0 { String::new() } else { unsafe { f4_oracle::game::text((name + 0x18) as *const u8) } }
}

#[test]
#[ignore = "needs the game's executable"]
fn bones_are_bent_as_in_the_game() {
    const APPLY: usize = 0x1_4073_b940;
    let game = game();
    let mut random = Random::new(31);
    for _ in 0..1000 {
        let (before, turn) = (places::place(&mut random), places::place(&mut random).rotation);
        let lift = random.between(-90.0, 90.0);
        let (mut effect, mut bone, mut list) = (Memory::new(), Node::new(), Memory::new());
        bone.0.set_transform(0x30, &before);
        list.set_transform(0, &Transform { rotation: turn, ..Transform::IDENTITY });
        list.set(0x30, bone.0.address());
        list.set(0x38, lift);
        effect.set(0x58, list.address());
        effect.set(0x68, 1u32);
        // SAFETY: the signature of `ApplyAdjustments`, for an effect with one still bone.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(APPLY)(effect.address()) };
        let mut ours = before;
        ground::apply(&Bend { lift, rotation: turn }, &mut ours);
        assert_eq!(ours.translation, bone.0.get::<Vec3>(0x60));
        assert_eq!(ours.rotation, Mat3::from_cols(bone.0.get(0x30), bone.0.get(0x40), bone.0.get(0x50)));
    }
}

/// The weapon of somebody: its kind, which hand casts, and both bones.
#[derive(Clone, Copy, Debug, Default)]
struct Armed {
    weapon: usize,
    source: u32,
    left: usize,
    right: usize,
    blood: usize,
}
static ARMED: Mutex<Armed> = Mutex::new(Armed { weapon: 0, source: 0, left: 0, right: 0, blood: 0 });
unsafe extern "win64" fn source(_: usize) -> u32 {
    ARMED.lock().unwrap().source
}
unsafe extern "win64" fn equip_index(_: usize, index: usize) -> usize {
    index
}
unsafe extern "win64" fn weapon(_: usize, result: *mut [usize; 2]) -> usize {
    // SAFETY: the game gives a place for a weapon and what it is an instance of.
    unsafe { *result = [ARMED.lock().unwrap().weapon, 0] };
    result as usize
}
unsafe extern "win64" fn left_bone() -> usize {
    ARMED.lock().unwrap().left
}
unsafe extern "win64" fn right_bone() -> usize {
    ARMED.lock().unwrap().right
}
unsafe extern "win64" fn blood_shape(_: usize) -> usize {
    ARMED.lock().unwrap().blood
}

#[test]
#[ignore = "needs the game's executable"]
fn magic_hangs_on_the_same_part_of_a_weapon() {
    const CONTROLLER: usize = 0x1_42d3_1998;
    const ATTACH_ROOT: usize = 15;
    const EXTENT: usize = 16;
    const BOW: u8 = 7;
    let mut game = game();
    let functions = [
        // `GetMagicEquipSlot`, `GetEquipIndex`, `GetCurrentWeapon`, both bones and `FindBloodDecalGeometry`.
        (0x1_40e1_1710, nothing as *const c_void),
        (0x1_403f_e540, equip_index as _),
        (0x1_40df_fd00, weapon as _),
        (0x1_40e7_0f50, left_bone as _),
        (0x1_40e7_0ef0, right_bone as _),
        (0x1_4281_cc40, blood_shape as _),
    ];
    // SAFETY: the signatures are the same as far as they are used.
    unsafe { replace_all(&mut game, &functions) };
    let mut random = Random::new(37);
    for case in 0..2000u32 {
        let [is_bow, casts_left, uses_blood, has_blood] = [1, 2, 4, 8].map(|bit| case & bit != 0);
        let mut nodes = [(); 5].map(|()| Node::new());
        let [left, right, on_left, on_right, blood] = nodes.each_ref().map(|node| node.0.address());
        for (bone, child) in [(0, on_left), (1, on_right)] {
            nodes[bone].0.set(0x1000, child);
            nodes[bone].0.set(0x128, nodes[bone].0.address() + 0x1000);
            nodes[bone].0.set(0x132, [1u16; 2]);
        }
        let bounds = nodes.each_mut().map(|node| {
            let bound = Sphere { center: places::place(&mut random).translation, radius: random.between(1.0, 50.0) };
            let place = places::place(&mut random);
            node.0.set_transform(0x70, &place);
            node.0.set(0xb0, bound.center);
            node.0.set(0xbc, bound.radius);
            (node.0.address(), place.translation, bound)
        });
        let mut held = Memory::new();
        held.set(0x2cf, if is_bow { BOW } else { 9u8 });
        let blood = if has_blood { blood } else { 0 };
        *ARMED.lock().unwrap() = Armed { weapon: held.address(), source: u32::from(!casts_left), left, right, blood };
        let mut functions = [nothing as *const () as usize; 0x40];
        functions[0xb0 / 8] = source as *const () as usize;
        let mut caster = Memory::new();
        caster.set(0, functions.as_ptr());
        let (person, mut shader) = (Person::new(), Memory::new());
        let record =
            EffectShader { flags: if uses_blood { EffectShader::USES_BLOOD } else { 0 }, ..Default::default() };
        shader.set(0xe8, record.flags);
        let mut controller = Memory::new();
        controller.set(0, CONTROLLER);
        controller.set(0x08, caster.address());
        controller.set(0x10, person.0.address());
        controller.set(0x18, shader.address());
        let theirs: usize = ask(&game, controller.address(), ATTACH_ROOT);
        let (bone, held) = match Hand::of(is_bow, casts_left) {
            Hand::Left => (left, on_left),
            Hand::Right => (right, on_right),
        };
        let ours = match Root::of(Some(&record)) {
            Root::Blood if has_blood => blood,
            Root::Blood => bone,
            Root::Weapon => held,
        };
        assert_eq!(ours, theirs, "case {case}");
        let (_, place, bound) = bounds.iter().find(|(node, ..)| *node == ours).unwrap();
        let theirs: f32 = ask(&game, controller.address(), EXTENT);
        // The original adds the squares in another order.
        assert!((extent(*place, bound) - theirs).abs() <= theirs * 1e-6, "case {case}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn each_weapon_has_its_own_blood() {
    /// `GetEffectForWeapon`, `ClearEffectForWeapon`, `ClearAllEffects` and `AddBlood`.
    const GET: usize = 0x1_4073_8ec0;
    const CLEAR: usize = 0x1_4073_90d0;
    const CLEAR_ALL: usize = 0x1_4073_91d0;
    const ADD: usize = 0x1_4073_9330;
    const UPDATE: usize = 0x1_4073_9410;
    let mut game = game();
    let functions = [
        // `EnableBloodDecalGeometry`, `SetWeaponBloodAmount`, `SetBloodParams`, `AddTempEffect` and `RemoveTempEffect`.
        (0x1_4281_cc70, nothing as *const c_void),
        (0x1_40f0_d920, take_effect as _),
        (0x1_40f0_d940, nothing as _),
    ];
    // SAFETY: the signatures are the same as far as they are used.
    unsafe { replace_all(&mut game, &functions) };
    let settings: BloodSettings = game.settings(0);
    let nodes: Vec<_> = (0..6).map(|_| Node::new()).collect();
    let mut random = Random::new(41);
    let mut ours = Weapons::default();
    let mut cleaned = 0;
    for _ in 0..3000 {
        let weapon = nodes[random.below(6) as usize].0.address();
        // SAFETY: the signatures of all these functions.
        unsafe {
            let get = |game: &Game| game.function::<unsafe extern "win64" fn(usize) -> usize>(GET)(weapon);
            match random.below(20) {
                0..8 => {
                    let amount = random.between(0.0, 0.4);
                    game.function::<unsafe extern "win64" fn(usize, f32)>(ADD)(get(&game), amount);
                    ours.blood(weapon, &settings).add(amount, &settings);
                }
                8 => {
                    game.function::<unsafe extern "win64" fn(usize)>(CLEAR)(weapon);
                    ours.clean(weapon);
                }
                9 if random.below(10) == 0 => {
                    game.function::<unsafe extern "win64" fn()>(CLEAR_ALL)();
                    ours.clean_all();
                }
                _ => {}
            }
            let seconds = random.between(0.0, 1.0);
            for (weapon, _) in ours.clone().iter() {
                let effect = game.function::<unsafe extern "win64" fn(usize) -> usize>(GET)(weapon);
                game.function::<unsafe extern "win64" fn(usize, f32) -> bool>(UPDATE)(effect, seconds);
            }
            cleaned += ours.update(seconds, &settings).len();
            for (weapon, amount) in ours.iter() {
                let effect = game.function::<unsafe extern "win64" fn(usize) -> usize>(GET)(weapon);
                assert_eq!(amount, at::<f32>(effect, 0x38));
            }
        }
    }
    // SAFETY: as above.
    unsafe { game.function::<unsafe extern "win64" fn()>(CLEAR_ALL)() };
    println!("{cleaned} weapons became clean");
    assert!(cleaned > 20);
}

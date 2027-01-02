//! Changes of the whole picture: what each does at a moment, and which there are.

use std::{ffi::c_void, sync::Mutex};

use f4_core::{
    maths::{Frustum, Sphere, Transform},
    random::Random,
};
use f4_forms::{FormId, FormType, Link, image::ImageModifier};
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_render::{
    View,
    finish_pass::{
        Finish,
        screens::look::{Change, Focus, Look, Mix, RadialBlur},
    },
};
use f4_scene::effects::draw::picture::{Elapsed, Moment, PictureId, Pictures, Target, at};
use glam::{Mat3, Mat4, Quat, Vec3};

use crate::{read, records};

/// `TESImageSpaceModifier::Apply`
const APPLY: usize = 0x1_4039_a430;
/// `ImageSpaceManager::ApplyModifier`, which mixes that into the look.
const MIX: usize = 0x1_427d_ace0;
const MANAGER: usize = 0x1_4672_20e8;
/// The camera of the world, for what is sharp and for blur around a point.
const CAMERA: usize = 0x1_4672_1ae0;
const BLUR_CAMERA: usize = 0x1_4673_3070;
/// `PlayerCamera::QCameraEquals`
const IS_CAMERA: usize = 0x1_4124_e7f0;

/// What the game mixes into a look: factors, what is added, what else it does, and how strong it is.
type Mixed = ([f32; 22], [f32; 22], [f32; 20], f32);

static MIXED: Mutex<Vec<Mixed>> = Mutex::new(Vec::new());

unsafe extern "win64" fn mix(
    _manager: usize,
    factors: *const [f32; 22],
    added: *const [f32; 22],
    change: *const [f32; 20],
    strength: f32,
) {
    // SAFETY: the game gives these.
    unsafe { MIXED.lock().unwrap().push((*factors, *added, *change, strength)) };
}

extern "win64" fn nothing() -> usize {
    0
}

/// The functions of a thing in the scene, which all do nothing.
static FUNCTIONS: [extern "win64" fn() -> usize; 80] = [nothing; 80];

/// Light, colors and the tint as the game has them one after the other.
fn numbers(look: &Look) -> [f32; 16] {
    let Look { finish, sunlight_scale, sky_scale, .. } = *look;
    let Finish { exposure: [most, least], average, adapt_speed, toe, bloom_threshold, bloom_scale, .. } = finish;
    let Finish { saturation, brightness, contrast, tint: [amount, red, green, blue], .. } = finish;
    let light = [adapt_speed, toe, bloom_threshold, bloom_scale, most, least, sunlight_scale, sky_scale, average];
    let colors = [saturation, brightness, contrast, amount, red, green, blue];
    std::array::from_fn(|place| if place < 9 { light[place] } else { colors[place - 9] })
}

/// The rest as the game has it one after the other.
fn others(change: &Change) -> [f32; 20] {
    let Change { fade: [amount, red, green, blue], blur, double_vision, radial_blur, focus, motion_blur } = *change;
    let RadialBlur { strength, ramp_up, start, ramp_down, down_start, center: [x, y] } = radial_blur;
    let Focus { strength: focused, distance, range, mode, vignette_radius, vignette_strength } = focus;
    [
        amount,
        red,
        green,
        blue,
        blur,
        double_vision,
        strength,
        ramp_up,
        start,
        ramp_down,
        down_start,
        x,
        y,
        focused,
        distance,
        range,
        vignette_radius,
        vignette_strength,
        mode,
        motion_blur,
    ]
}

fn are_close(ours: &[f32], theirs: &[f32]) -> bool {
    ours.len() == theirs.len()
        && ours.iter().zip(theirs).all(|(ours, theirs)| (ours - theirs).abs() <= theirs.abs().max(1.0) * 2e-3)
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn changes_do_the_same_at_every_moment() {
    /// The value without a name in `ImageModifier`.
    const AVERAGE: usize = 8;
    let records = records::<ImageModifier>();
    assert!(records.len() > 100, "only {}", records.len());
    let mut random = Random::new(11);
    let mut game = game();
    let manager = Memory::new();
    // SAFETY: the signatures are the same as far as they are used, and the global is a pointer.
    unsafe {
        game.replace(IS_CAMERA, nothing as *const c_void);
        game.global::<usize>(MANAGER).write(manager.address());
    }
    let (mut with_target, mut compared) = (0, 0);
    for (version, data) in &records {
        let form = game.load_form(ImageModifier::TAG, *version, data);
        let mut modifier = read::<ImageModifier>(*version, data);
        for round in 0..24 {
            // Few records want their target to be sharp, so others do that here too.
            let wants = [random.below(3) == 0, random.below(3) == 0];
            if round == 12 {
                // No record changes the average brightness, so here it gets what is for the saturation.
                for values in [&mut modifier.factors, &mut modifier.additions] {
                    values.swap(AVERAGE, ImageModifier::SATURATION);
                }
                // SAFETY: the form has two addresses at each of these.
                unsafe { std::ptr::swap((form.address + 0x1a0) as *mut [usize; 2], (form.address + 0x230) as *mut _) };
            }
            if round >= 12 {
                [modifier.radial_blur.is_at_target, modifier.focus.is_at_target] = wants;
                for (offset, wants) in [(0xe8, wants[0]), (0x100, wants[1])] {
                    // SAFETY: the form has a `bool` at each of these.
                    unsafe { ((form.address + offset) as *mut u8).write(wants.into()) };
                }
            }
            let mut number = |range: f32| random.signed_unit() * range;
            let rotation = Mat3::from_quat(Quat::from_xyzw(number(1.0), number(1.0), number(1.0), 1.0).normalize());
            let frustum =
                Frustum { left: -0.8, right: 0.8, top: 0.5, bottom: -0.5, near: 15.0, far: 1e4, orthographic: false };
            let place = Vec3::new(number(50.0), number(50.0), number(50.0));
            let view = View::new(&Transform { rotation, translation: place, scale: 1.0 }, &frustum);
            // Something in front of the camera, as numbers get huge beside it.
            let ahead = rotation * Vec3::new(300.0 + number(200.0), number(200.0), number(200.0));
            let bound = Sphere { center: place + ahead, radius: if number(1.0) > 0.5 { 0.0 } else { 20.0 } };
            let target = Target { bound: Some(bound), place: place + ahead * 2.0 };
            let has_target = number(1.0) > -0.5;
            let age = (number(0.6) + 0.5) * modifier.duration;
            let strength = number(1.0).abs() * 1.5;

            let mut camera = Memory::new();
            camera.set(0xa0, view.position);
            let to_picture = view.combined() * Mat4::from_translation(-view.position);
            camera.set(0x120, to_picture.transpose().to_cols_array());
            camera.set(0x184, [0.0_f32, 1.0, 1.0, 0.0]);
            let mut thing = Memory::new();
            thing.set(0, FUNCTIONS.as_ptr());
            thing.set(0xa0, target.place);
            thing.set(0xb0, bound.center.extend(bound.radius));
            // SAFETY: the signature of the function. The globals are pointers to cameras.
            unsafe {
                game.global::<usize>(CAMERA).write(camera.address());
                game.global::<usize>(BLUR_CAMERA).write(camera.address());
                type Apply = unsafe extern "win64" fn(usize, f32, f32, usize);
                let thing = if has_target { thing.address() } else { 0 };
                game.with_replaced(MIX, mix as *const c_void, |game| {
                    game.function::<Apply>(APPLY)(form.address, age, strength, thing);
                });
                game.global::<usize>(CAMERA).write(0);
                game.global::<usize>(BLUR_CAMERA).write(0);
            }
            let (factors, added, change, told) = MIXED.lock().unwrap().pop().unwrap();
            let Moment { factors: our_factors, additions, change: our_change } =
                at(&modifier, age, strength, has_target.then_some(target), &view);
            assert_eq!(told, strength);
            let our_factors = numbers(&our_factors);
            assert!(are_close(&our_factors, &factors[..16]), "{our_factors:?}, {factors:?}");
            // There is no tint among what is added.
            let additions = &numbers(&additions)[..13];
            assert!(are_close(additions, &added[..13]), "{additions:?}, {added:?}");
            let our_change = others(&our_change);
            assert!(are_close(&our_change, &change), "{our_change:?}, {change:?}");
            with_target +=
                usize::from(has_target && (modifier.radial_blur.is_at_target || modifier.focus.is_at_target));
            compared += 1;
        }
    }
    // SAFETY: as above.
    unsafe { game.global::<usize>(MANAGER).write(0) };
    println!("{compared} moments of {} records, {with_target} with a target", records.len());
    assert!(with_target > 100);
}

/// Changes that the game and we have: the address and the record of each.
type Known = [(usize, ImageModifier); 4];

/// Changes of the owner's game that have an end soon, and one that has none.
fn known(game: &Game) -> Known {
    let records = records::<ImageModifier>();
    let mut known = records.iter().map(|(version, data)| {
        let modifier = read::<ImageModifier>(*version, data);
        (modifier, version, data)
    });
    let mut find = |fits: &dyn Fn(&ImageModifier) -> bool| {
        let (modifier, version, data) = known.by_ref().find(|(modifier, ..)| fits(modifier)).unwrap();
        (game.load_form(ImageModifier::TAG, *version, data).address, modifier)
    };
    let changes = |modifier: &ImageModifier| modifier.factors.iter().filter(|keys| !keys.is_empty()).count() > 2;
    let soon = |modifier: &ImageModifier| modifier.is_animated && (0.2..4.0).contains(&modifier.duration);
    let mut ends = || find(&|modifier| soon(modifier) && changes(modifier));
    let [first, second, third] = [ends(), ends(), ends()];
    [first, second, third, find(&|modifier| !modifier.is_animated)]
}

fn link(place: usize) -> Link<ImageModifier> {
    Link::new(FormId(place as u32 + 1))
}

fn record(modifiers: &Known, link: Link<ImageModifier>) -> Option<&ImageModifier> {
    modifiers.get(link.id.0 as usize - 1).map(|(_, modifier)| modifier)
}

/// Both lists of what goes on. The world of the game has nothing but that.
struct Both<'a> {
    game: &'a Game,
    modifiers: &'a Known,
    world: Box<Memory>,
    ours: Pictures<()>,
    /// The changes of the game, with ours.
    pairs: Vec<(usize, PictureId)>,
}

impl Both<'_> {
    /// Something happens to one of the changes, in both lists.
    fn act(&mut self, random: &mut Random) {
        const BEGIN: usize = 0x1_4039_6840;
        const BEGIN_ONCE: usize = 0x1_4039_6a70;
        const END: usize = 0x1_4039_6c50;
        const REMOVE: usize = 0x1_4039_6340;
        const CROSS_TO: usize = 0x1_4039_6f60;
        const LET_GO: usize = 0x1_4039_71f0;
        const IN_MENU: u32 = 8;
        type Begin = unsafe extern "win64" fn(usize, f32, usize) -> usize;
        let Self { game, modifiers, ours, pairs, .. } = self;
        let place = random.below(4) as usize;
        let (form, strength, seconds) = (modifiers[place].0, random.unit(), random.between(0.0, 2.0));
        let first = pairs.iter().copied().find(|(_, id)| ours.iter().any(|shown| shown.id == *id));
        // SAFETY: the signatures of the functions, with forms and changes of the game.
        unsafe {
            match random.below(9) {
                0 | 1 => {
                    let theirs = game.function::<Begin>(BEGIN)(form, strength, 0);
                    pairs.push((theirs, ours.begin(link(place), strength, None)));
                }
                2 => {
                    let theirs = game.function::<Begin>(BEGIN_ONCE)(form, strength, 0);
                    let new = ours.begin_once(link(place), strength, None);
                    assert_eq!(new.is_some(), theirs != 0);
                    pairs.extend(new.map(|new| (theirs, new)));
                }
                3 => {
                    game.function::<unsafe extern "win64" fn(usize)>(END)(form);
                    ours.end(link(place));
                }
                4 => {
                    game.function::<Begin>(CROSS_TO)(form, seconds, 0);
                    ours.cross_to(link(place), seconds);
                }
                5 => {
                    game.function::<unsafe extern "win64" fn(f32)>(LET_GO)(seconds);
                    ours.let_go(seconds);
                }
                6 => {
                    if let Some((theirs, id)) = first {
                        game.function::<unsafe extern "win64" fn(usize)>(REMOVE)(theirs);
                        ours.remove(id);
                    }
                }
                7 => {
                    if let Some((theirs, id)) = first {
                        *((theirs + 0x24) as *mut u32) |= IN_MENU;
                        ours.get_mut(id).unwrap().in_menu = true;
                    }
                }
                _ => {}
            }
        }
    }

    fn go_on(&mut self, elapsed: Elapsed) {
        /// `Main::OnIdle_UpdateImageSpace`
        const UPDATE: usize = 0x1_40d3_a330;
        /// How long the last picture took for the game, in truth, and for the game as shaders know it.
        const ELAPSED: [usize; 3] = [0x1_45b5_b6d0, 0x1_45b5_b6d4, 0x1_4672_1b9c];
        // SAFETY: the globals are numbers, and the signature is that of the function.
        unsafe {
            for (address, value) in ELAPSED.into_iter().zip([elapsed.game, elapsed.real, elapsed.game]) {
                self.game.global::<f32>(address).write(value);
            }
            self.game.function::<unsafe extern "win64" fn(usize, bool)>(UPDATE)(0, true);
        }
        let Self { modifiers, ours, .. } = self;
        ours.update(elapsed, |link| record(modifiers, link));
    }

    /// What the game has in its list: the record, strength and age of each.
    fn theirs(&self) -> Vec<(Link<ImageModifier>, f32, f32)> {
        let mut theirs = Vec::new();
        let mut node = self.world.address() + CHANGES;
        while node != 0 {
            // SAFETY: the list has a change and then the next node. A change has its record, strength and age.
            unsafe {
                let [change, next]: [usize; 2] = (node as *const [usize; 2]).read();
                if change != 0 {
                    let at = |offset: usize| change + offset;
                    let form = *(at(0x28) as *const usize);
                    let place = self.modifiers.iter().position(|(address, _)| *address == form).unwrap();
                    theirs.push((link(place), *(at(0x10) as *const f32), *(at(0x20) as *const f32)));
                }
                node = next;
            }
        }
        theirs
    }
}

/// Where `TES` has the list of all changes.
const CHANGES: usize = 0xa0;

#[test]
#[ignore = "needs the game's executable and plugins"]
fn changes_come_and_go_as_in_the_game() {
    /// Where the manager has the address of the look of the place, and the numbers of what comes out.
    const PLACE: usize = 0x60;
    const MIXED_LOOK: usize = 0x80;
    const MIXED_CHANGE: usize = MIXED_LOOK + 0x58;
    /// Where the blur around a point is among those.
    const RADIAL_BLUR: usize = 6;
    /// How much the settings blur what moves.
    const MOTION_BLUR: usize = 0x1a8;
    const WORLD: usize = 0x1_45aa_4288;
    const WORLD_ROOT: usize = 0x1_45aa_4358;
    /// The two that give way to each other.
    const FADES: usize = 0x1_459d_66c0;
    let mut random = Random::new(23);
    let game = game();
    let [mut manager, root] = [(); 2].map(|()| Memory::new());
    let look = Look::default();
    let mut place = [0.0_f32; 22];
    place[..16].copy_from_slice(&numbers(&look));
    place[19] = look.focus.mode;
    manager.set(PLACE, place.as_ptr());
    // SAFETY: the globals are pointers.
    unsafe {
        game.global::<usize>(MANAGER).write(manager.address());
        game.global::<usize>(WORLD_ROOT).write(root.address());
    }
    let modifiers = known(&game);
    let (mut most, mut steps, mut changed) = (0, 0, 0);
    let frustum = Frustum { left: -0.8, right: 0.8, top: 0.5, bottom: -0.5, near: 15.0, far: 1e4, orthographic: false };
    let view = View::new(&Transform::IDENTITY, &frustum);
    for round in 0..150 {
        let world = Memory::new();
        // SAFETY: the globals are pointers. Nothing goes on at first.
        unsafe {
            game.global::<usize>(WORLD).write(world.address());
            game.global::<[usize; 2]>(FADES).write([0; 2]);
        }
        let mut both = Both { game: &game, modifiers: &modifiers, world, ours: Pictures::default(), pairs: Vec::new() };
        for step in 0..40 {
            both.act(&mut random);
            both.go_on(Elapsed { game: random.between(0.0, 0.4), real: random.between(0.0, 0.4) });
            let ours: Vec<_> = both.ours.iter().map(|shown| (shown.modifier, shown.strength, shown.age)).collect();
            assert_eq!(ours, both.theirs(), "round {round}, step {step}");
            let mut mix = Mix::new(&look, manager.get(MOTION_BLUR));
            both.ours.mix(&mut mix, &view, |link| record(&modifiers, link), |()| None);
            let (our_look, our_change) = mix.finish();
            let theirs: [f32; 22] = manager.get(MIXED_LOOK);
            assert!(are_close(&numbers(&our_look), &theirs[..16]), "{our_look:?}, {theirs:?}");
            let mut theirs: [f32; 20] = manager.get(MIXED_CHANGE);
            if theirs[RADIAL_BLUR] == 0.0 {
                // The game forgets how strong a blur was, but not where. One sees nothing of that.
                theirs[RADIAL_BLUR..RADIAL_BLUR + 7].fill(0.0);
            }
            assert!(are_close(&others(&our_change), &theirs), "{our_change:?}, {theirs:?}");
            changed += usize::from(our_look != look);
            most = most.max(ours.len());
            steps += 1;
        }
    }
    // SAFETY: as above.
    unsafe {
        for address in [WORLD, WORLD_ROOT, MANAGER] {
            game.global::<usize>(address).write(0);
        }
    }
    println!("{steps} steps, up to {most} changes at once, {changed} with another look");
    assert!(most >= 5 && changed > steps / 2);
}

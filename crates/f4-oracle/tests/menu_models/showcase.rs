//! The thing that the player turns, moves and brings nearer: after the same steps it is at the same place.

use f4_core::{maths::Transform, random::Random, settings};
use f4_formats::{nif::Nif, plugin::Tag};
use f4_forms::{FormId, transform::Transform as Preview};
use f4_oracle::{game::Game, scenes::SceneObject};
use f4_scene::menus::{Exhibit, extent};
use f4_ui::models::{
    Showcase,
    showcase::{Hand, Item, Need, ShowcaseSettings, Spot},
    usual,
    view::{CameraSettings, View},
};
use glam::{Mat3, Vec2, Vec3};

use super::{
    Address, call,
    items::{each_mesh, exhibits, sample},
    meshes::{load, ready},
    read,
    stages::{self, field, set_size},
    write, zeros,
};

/// Fields of `Inventory3DManager`.
const FLAGS: usize = 0x10;
const SPOT: usize = 0x14;
const SCALE: usize = 0x20;
const SHOWN: usize = 0x30;
const COUNT: usize = 0x40;
const FIRST_TURN: usize = 0x60;
const STAGE: usize = 0xc0;
const ZOOM: usize = 0x12c;
const IS_CENTERED: u8 = 0x20;
const IS_ON_SCREEN: u8 = 0x10;
/// How long a frame takes.
const SECONDS: usize = 0x1_45b5_b6d4;
/// How many things the game keeps. Then it lets go of the first one, which needs more of the game.
const MOST: usize = 6;

settings! {
    /// For who wants to look up by moving the mouse down.
    struct Inverted {
        is_inverted: bool = Preferences("bInvertYValues:Controls", false),
    }
}

/// The game's showcase and ours.
struct Both<'a> {
    game: &'a Game,
    manager: Address,
    ours: Showcase<usize>,
    /// How many were shown.
    count: usize,
    /// How much more errors count that are in the angle that a thing took over. A thing that stands nearly upright has
    /// angles that change much with the smallest turn.
    spread: f32,
}

/// A thing for both.
struct Thing<'a> {
    path: String,
    scene: SceneObject<'a>,
    /// The form of the game.
    form: Address,
    item: Item,
}

/// Sizes of pictures.
const SIZES: [[u32; 2]; 3] = [[1920, 1080], [1280, 800], [1024, 768]];

impl<'a> Both<'a> {
    fn new(game: &'a Game, number: u32, random: &mut Random) -> Self {
        let size = SIZES[random.below(3) as usize];
        set_size(game, size);
        // Made-up settings can have edges that no thing reaches, or none at all. Both have to do the same then.
        let settings: ShowcaseSettings = game.settings(if number.is_multiple_of(3) { 0 } else { number });
        let stage = format!("Showcase {number}");
        stages::create(game, &stage, 7, 0.0);
        let manager = zeros(0x140);
        call!(game, 0x1_4128_9f80, fn(Address) -> Address, manager);
        write(manager, STAGE, stages::name(game, &stage));
        let mut ours = Showcase::new(settings, View::new(None, false, &game.settings::<CameraSettings>(0)), size);
        ours.settings.is_on = true;
        ours.mouse = game.settings(number);
        // Looking up and down can be turned around, but things in menus stay as they are.
        game.settings::<Inverted>(number);
        ours.is_centered = random.below(3) > 0;
        let centered = if ours.is_centered { IS_CENTERED } else { 0 };
        write(manager, FLAGS, IS_ON_SCREEN | centered);
        ours.scale = [1.0, 0.6, -0.5][random.below(3) as usize];
        write(manager, SCALE, ours.scale);
        let part = |random: &mut Random| random.below(101) as f32 / 100.0;
        let at = Vec2::new(part(random), part(random));
        ours.spot = Spot { at, distance: 0.5 + part(random) };
        call!(game, 0x1_4128_b630, fn(Address, &Vec3, bool), manager, &at.extend(ours.spot.distance), true);
        Self { game, manager, ours, count: 0, spread: 1.0 }
    }

    /// Lets both show something.
    fn show(&mut self, thing: &Thing<'_>) {
        // A model as it comes from its file.
        thing.scene.place(&thing.item.own_place);
        thing.scene.update(None);
        let model = thing.scene.address();
        let add = 0x1_4128_c8d0;
        call!(
            self.game,
            add,
            fn(Address, Address, Address, &Address, u64),
            self.manager,
            thing.form,
            thing.form,
            &model,
            0
        );
        if !self.ours.is_centered && thing.item.preview.is_none() {
            // The game only notes how a thing is turned at first if it is in the middle or its form says it. Otherwise
            // it compares with another thing later.
            write(self.manager, FIRST_TURN, [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0_f32]]);
        }
        // The game has it at its place with the next frame.
        call!(self.game, 0x1_4128_a520, fn(Address), self.manager);
        assert_ne!(self.ours.ask(self.count), Need::Nothing);
        self.ours.show(&self.count, thing.item.clone());
        self.count += 1;
    }

    #[track_caller]
    fn compare(&self, thing: &Thing<'_>, after: &str) {
        let about = || format!("{} after {after}, number {}", thing.path, self.count);
        let model = thing.scene.address();
        let ours = self.ours.transform().unwrap();
        let axes = [0x30, 0x40, 0x50].map(|offset| read::<Vec3>(model, offset));
        let (place, scale): (Vec3, f32) = (read(model, 0x60), read(model, 0x6c));
        let bounds = self.ours.shown().unwrap().bounds();
        // Each step adds the errors of calculating with places that far away.
        let reach = place.distance(bounds.center) + bounds.radius;
        let turned = 1e-4 * self.spread;
        let tolerance = place.length() * 2e-5 + reach * turned + 1e-3;
        if !ours.translation.abs_diff_eq(place, tolerance) {
            let mut theirs = f4_core::maths::Sphere::default();
            call!(self.game, 0x1_4128_e9b0, fn(usize, &mut f4_core::maths::Sphere), model, &mut theirs);
            eprintln!(
                "{} spot {:?} scale {} centered {}\n ours {ours:?} {bounds:?}\n theirs {place} {scale} {theirs:?}",
                about(),
                self.ours.spot,
                self.ours.scale,
                self.ours.is_centered
            );
        }
        assert!(ours.translation.abs_diff_eq(place, tolerance), "{}: {} {place}", about(), ours.translation);
        // The game has a quick and rough function for angles, which it needs to turn a thing as the last one.
        for (ours, theirs) in ours.rotation.to_cols_array_2d().into_iter().zip(axes) {
            assert!(Vec3::from(ours).abs_diff_eq(theirs, turned), "{}: {ours:?} {theirs}", about());
        }
        assert_eq!(ours.scale, scale, "{}", about());
    }

    /// Lets the player do something to both, and says what.
    fn step(&mut self, random: &mut Random) -> String {
        let (game, manager) = (self.game, self.manager);
        let mut number = |most: f32| (random.below(2001) as f32 / 1000.0 - 1.0) * most;
        let pair = Vec2::new(number(1.0), number(1.0));
        let frame = [1.0 / 60.0, 1.0 / 30.0, 0.004][random.below(3) as usize];
        write(SECONDS, 0, frame);
        match random.below(7) {
            0 => {
                let by = pair * if random.below(3) == 0 { 4.0 } else { 0.2 };
                call!(game, 0x1_4128_b2a0, fn(Address, &Vec2), manager, &by);
                self.ours.pan(by);
                format!("moving by {by}")
            }
            1 => {
                let by = pair.x * 20.0;
                call!(game, 0x1_4128_b3d0, fn(Address, f32), manager, by);
                self.ours.zoom(by);
                format!("bringing nearer by {by}")
            }
            2 => {
                let by = pair * 0.1;
                call!(game, 0x1_4128_bf60, fn(Address, &Vec2), manager, &by);
                self.ours.turn(by);
                format!("turning by {by}")
            }
            3 => {
                let moved = [(pair.x * 30.0) as i32, (pair.y * 30.0) as i32];
                let event = event(1, "");
                write(event, 0x38, moved);
                call!(game, 0x1_4128_ba20, fn(Address, Address), manager, event);
                let is_taken = self.ours.feel(Hand::Mouse(moved), frame);
                assert_eq!(read::<u32>(event, 0x24) == 2, is_taken);
                format!("moving the mouse by {moved:?}")
            }
            4 => {
                let stick = if random.below(4) == 0 { Vec2::ZERO } else { pair };
                let event = event(3, "RightStick");
                write(event, 0x28, stages::name(game, "RightStick"));
                write(event, 0x38, stick);
                call!(game, 0x1_4128_b8b0, fn(Address, Address), manager, event);
                assert_eq!(self.ours.feel(Hand::Stick(stick), frame), read::<u32>(event, 0x24) == 2);
                format!("moving the stick to {stick}")
            }
            _ => {
                let is_held = random.below(2) == 1;
                let event = event(0, "Click");
                write(event, 0x28, stages::name(game, "Click"));
                // A button of the mouse.
                write(event, 0x8, 1);
                // How far the button is pressed, and for how long.
                write(event, 0x38, [f32::from(u8::from(is_held)), 0.0]);
                call!(game, 0x1_4128_bb50, fn(Address, Address), manager, event);
                assert!(self.ours.feel(Hand::Hold(is_held), frame));
                format!("holding it: {is_held}")
            }
        }
    }

    /// Lets the next thing take something over from this one.
    fn keep(&mut self, random: &mut Random) -> &'static str {
        match random.below(3) {
            0 => {
                call!(self.game, 0x1_4128_be80, fn(Address), self.manager);
                self.ours.keep_turn();
                let up = self.ours.transform().unwrap().rotation.x_axis.z;
                self.spread = (self.spread / (1.0 - up * up).max(1e-4).sqrt()).min(100.0);
                "being shown, turned as the last one"
            }
            1 => {
                call!(self.game, 0x1_4128_be30, fn(Address), self.manager);
                self.ours.keep_place();
                "being shown in the place of the last one"
            }
            _ => {
                self.spread = 1.0;
                "being shown"
            }
        }
    }
}

/// An `InputEvent` whose name the game finds with the third of its functions.
fn event(kind: u32, _: &str) -> Address {
    extern "win64" fn user_event(event: Address) -> Address {
        event + 0x28
    }
    let event = zeros(0x50);
    write(event, 0, vec![user_event as *const std::ffi::c_void; 8].leak().as_ptr());
    write(event, 0x10, kind);
    event
}

/// A form of the game that is shown like this.
fn form(game: &Game, can_turn: bool, preview: Option<&Preview>) -> Address {
    /// The place of `GetPreviewTransform` in the table of functions.
    const PREVIEW: usize = 0x228;
    let form = game.load_form(Tag(if can_turn { *b"MISC" } else { *b"LIGH" }), 131, &[]).address;
    if let Some(preview) = preview {
        let Preview { position, rotation, scale, zoom } = *preview;
        let numbers = [position.to_array().as_slice(), &rotation.to_array(), &[scale], &zoom].concat();
        let data: Vec<u8> = numbers.iter().flat_map(|number| number.to_le_bytes()).collect();
        let field = [&b"DATA"[..], &(data.len() as u16).to_le_bytes(), &data].concat();
        let transform = game.load_form(Tag(*b"TRNS"), 131, &field).address;
        let function: Address = read(read(form, 0), PREVIEW);
        let holder = call!(game, function, fn(Address) -> Address, form);
        assert_ne!(holder, 0);
        write(holder, 8, transform);
    }
    form
}

fn thing<'a>(game: &'a Game, path: &str, exhibit: &Exhibit<'_>, contents: &[u8], mesh: &Nif) -> Thing<'a> {
    // A model that is turned in its file is not in the middle in the game if its form does not say how it is shown, as
    // the game looks for its middle before it turns it back.
    let own_place = mesh.blocks[mesh.roots[0].0.unwrap()].placed().unwrap().transform;
    let own_place = Transform { rotation: Mat3::IDENTITY, ..own_place };
    let item = Item { bounds: extent(mesh), own_place, preview: exhibit.preview.cloned(), can_turn: exhibit.can_turn };
    Thing {
        path: path.to_owned(),
        scene: load(game, contents),
        form: form(game, item.can_turn, item.preview.as_ref()),
        item,
    }
}

/// The things of the owner, one for each mesh, with what menus show.
fn by_path() -> std::collections::BTreeMap<String, (FormId, Exhibit<'static>)> {
    exhibits()
        .into_iter()
        .map(|(id, exhibit)| (exhibit.path.to_ascii_lowercase().replace('/', "\\"), (id, exhibit)))
        .collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn things_move_as_in_the_game() {
    let game = ready();
    let all = by_path();
    let mut random = Random::new(21);
    let mut things = Vec::new();
    let paths = sample(all.keys().map(String::as_str).collect(), 12);
    each_mesh(paths, |path, contents, mesh| things.push(thing(&game, path, &all[path].1, &contents, &mesh)));
    // What has no triangles turns around the camera in the game, and around itself here. Nobody sees it.
    things.retain(|thing| thing.item.bounds.radius > 0.0);
    // A few that no form says how to show, and lamps that do not turn.
    for (number, thing) in things.iter_mut().enumerate() {
        if number % 9 == 0 || number % 14 == 1 {
            let can_turn = number % 14 != 1;
            let item = Item {
                preview: thing.item.preview.clone().filter(|_| number % 9 != 0),
                can_turn,
                ..thing.item.clone()
            };
            thing.form = form(&game, can_turn, item.preview.as_ref());
            thing.item = item;
        }
    }
    assert!(things.iter().filter(|thing| thing.item.preview.is_some()).count() > 50);
    let mut moved = 0;
    for (number, things) in things.chunks(MOST).enumerate() {
        let mut both = Both::new(&game, number as u32, &mut random);
        let mut after = "being shown";
        for thing in things {
            both.show(thing);
            both.compare(thing, after);
            let zoom = both.ours.zoom_limits();
            let (out, near): (f32, f32) = (read(both.manager, ZOOM), read(both.manager, ZOOM + 4));
            let ShowcaseSettings { nearest, farthest, .. } = both.ours.settings;
            assert_eq!(zoom, [nearest * near, -(farthest * out)]);
            for _ in 0..12 {
                let after = both.step(&mut random);
                both.compare(thing, &after);
                moved += 1;
            }
            after = both.keep(&mut random);
        }
        assert_eq!(read::<u32>(both.manager, COUNT) as usize, things.len());
        assert_ne!(read::<Address>(both.manager, SHOWN), 0);
    }
    assert!(moved > 1000, "{moved}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn every_form_is_shown_at_the_same_place() {
    let game = ready();
    set_size(&game, SIZES[0]);
    let previews: Vec<_> = super::items::FORMS.transforms.iter().collect();
    assert!(previews.len() > 100, "{}", previews.len());
    // One small thing for all: how a form wants to be shown does not depend on its model.
    let all = by_path();
    let (path, (_, exhibit)) = all.iter().find(|(path, _)| path.contains("bobbypin")).expect("there are bobby pins");
    let mut found = None;
    each_mesh([path.as_str()], |path, contents, mesh| found = Some(thing(&game, path, exhibit, &contents, &mesh)));
    let mut thing = found.unwrap();
    let mut random = Random::new(1);
    for (number, previews) in previews.chunks(MOST).enumerate() {
        let mut both = Both::new(&game, number as u32 * 3, &mut random);
        for preview in previews {
            thing.item.preview = Some(preview.data.clone());
            thing.form = form(&game, true, Some(&preview.data));
            both.show(&thing);
            both.compare(&thing, &format!("being shown like {:?}", preview.name));
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn things_have_the_same_lights() {
    let game = ready();
    set_size(&game, SIZES[0]);
    let all = by_path();
    let (path, (_, exhibit)) = all.first_key_value().unwrap();
    let mut random = Random::new(2);
    each_mesh([path.as_str()], |path, contents, mesh| {
        let thing = thing(&game, path, exhibit, &contents, &mesh);
        for seed in 0..5 {
            let lights: usual::ItemLights = game.settings(seed);
            let mut both = Both::new(&game, 1000 + seed, &mut random);
            both.show(&thing);
            let stage = stages::find(&game, &format!("Showcase {}", 1000 + seed));
            stages::compare_lights(stage, field::THING_LIGHTS, &usual::item_lights(&lights));
            assert_eq!(read::<Address>(stage, field::THING), thing.scene.address());
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn what_somebody_hides_is_hidden() {
    let game = stages::prepared();
    set_size(&game, SIZES[0]);
    let mut random = Random::new(8);
    let mut both = Both::new(&game, 2000, &mut random);
    let stage = stages::find(&game, "Showcase 2000");
    let names = ["ContainerMenu", "InventoryMenu", "Something"];
    for _ in 0..200 {
        let name = names[random.below(3) as usize];
        let theirs = stages::name(&game, name);
        if random.below(2) == 0 {
            call!(game, 0x1_4128_b720, fn(Address, &Address), both.manager, &theirs);
            both.ours.hide(f4_core::name::Name::new(name));
        } else {
            call!(game, 0x1_4128_b670, fn(Address, &Address), both.manager, &theirs);
            both.ours.reveal(f4_core::name::Name::new(name));
        }
        assert_eq!(both.ours.is_seen(), read::<bool>(stage, field::SHOWS_THING));
    }
}

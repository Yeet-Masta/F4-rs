//! Who the menu for looks is opened for, and with what.

use std::fmt::Write as _;

use f4_core::random::Random;
use f4_forms::{
    FormId, Link,
    list::FormList,
    person::{Looks, Person},
    race::Head,
};
use f4_platform::input::layers::Actions;
use f4_ui::{
    menus::looks::{self as menu, Choices, Editor, Mode, Opening, Source},
    movie::screen::Fit,
};

use super::{
    ROOT,
    around::{ACTORS, Engine, SCENE, Scene, actor, global, model},
};
use crate::{
    people::{self, IS_STRICT, Known, RACES},
    stage::{Dice, Ours, Theirs, take_done},
    world::{Address, World, call, get, lock, memory, set},
};

/// A file that maps what the movie shows in another way, for regions of both sexes. All shades are those of the owner's.
fn any_mapping(known: &Known, race: FormId, random: &mut Random) -> String {
    let mut text = String::from(";Made up\r\n");
    for (place, region) in known.regions(race).concat().iter().enumerate() {
        let axes = (0..6).map(|_| ["X", "Y", "Z", "-X", "-y", "-z"][random.below(6) as usize]).collect::<Vec<_>>();
        let (shade, remark) = (place % 22 * 5 + 25, random.below(12));
        let _ = write!(text, "Region\t{}\t{}\t{shade}\t{remark}\t;Region\r\n", region.id, axes.join("\t"));
        for (place, slider) in region.sliders.iter().enumerate() {
            // Each region has one for each of the first two axes, as the game's menu does not survive others.
            let axis = if random.below(2) == 0 { "-" } else { "" }.to_owned() + if place == 0 { "1" } else { "2" };
            let _ = write!(text, "Slider\t{slider}\t{axis}\r\n");
        }
    }
    text
}

/// What one test of the menu is about.
pub struct Case {
    pub mode: Mode,
    pub race: FormId,
    /// Whether there are two people to choose from.
    pub has_two: bool,
    /// The sexes of both. Without a second one, that is the sex that nobody has.
    pub sexes: [usize; 2],
    /// The people of the game: two to choose from, and the husband.
    pub people: [Address; 3],
    /// The husband and the wife of the plugins, `PlayerSpouseMale` and `PlayerSpouseFemale`.
    pub spouses: [Address; 2],
}

impl Case {
    fn new(known: &Known, round: u64) -> Self {
        let mode = Mode::from_number((round % 4) as u32).unwrap();
        let race = RACES[usize::from(round % 7 == 6)];
        let (has_two, sex) = (mode == Mode::Beginning && round % 3 != 2, (round / 4 % 2) as usize);
        let sexes = if has_two { [0, 1] } else { [sex, 1 - sex] };
        let people = [sexes[0], sexes[1], 0].map(|sex| known.new_person(race, sex));
        let spouses = [0, 1].map(|sex| known.new_person(race, sex));
        Self { mode, race, has_two, sexes, people, spouses }
    }

    fn head(&self, known: &'static Known, sex: usize) -> &'static Head {
        &known.forms.races.get(self.race).unwrap().data.heads[sex]
    }
}

/// Changes somebody of the game at random, so that there is something to begin with.
fn change_at_random(known: &Known, case: (FormId, usize), person: Address, random: &mut Random) {
    let (race, sex) = case;
    let editor = memory(0x600);
    call!(0x1_40ca_af70, (Address, Address, bool) -> Address, editor, actor(person), true);
    call!(0x1_40ca_b620, (Address, Address, u32), editor, std::ptr::null_mut(), 1);
    for kind in [2, 3, 4] {
        call!(0x1_40ca_d7d0, (Address, i32, u32), editor, kind, random.below(20));
    }
    call!(0x1_40ca_d540, (Address, u32), editor, random.below(20));
    call!(0x1_40ca_f980, (Address, u32), editor, random.below(8));
    for region in known.regions(race)[sex] {
        call!(0x1_40ca_ed00, (Address, u32, u32, f32), editor, region.id, random.below(6), random.unit());
        call!(0x1_40ca_e010, (Address, u32, i32, f32), editor, region.id, random.below(9) as i32, random.signed_unit());
    }
    for _ in 0..4 {
        let [group, place] = [random.below(8), random.below(10)];
        call!(0x1_40cb_0210, (Address, u32, u32, f32, bool), editor, group, place, random.unit(), false);
    }
    let weight = [random.unit(), 0.25, 0.25];
    call!(0x1_40ca_ce60, (Address, *const [f32; 3]), editor, &weight);
}

/// Tells the game who is who, and gives the actors of the two people and the husband.
fn cast(world: &mut World, known: &Known, case: &Case) -> [Address; 3] {
    let actors = case.people.map(actor);
    *lock(&ACTORS) = actors.map(|actor| actor as usize);
    for (place, spouse) in [0x1_459d_ad60, 0x1_459d_ad98].into_iter().zip(case.spouses) {
        world.set_global(place, spouse as u64);
    }
    // Nobody else is the player, which matters for tints.
    world.set_global(0x1_45aa_4388, actors[0] as u64);
    world.set_global(0x1_459d_6fd0, actors[0] as u64);
    let tints = memory(0x40);
    // `BSTArrayHeapAllocator` and `BSTArrayBase`
    call!(0x1_41b1_0fd0, (Address) -> Address, tints);
    call!(0x1_41b1_0d00, (Address) -> Address, tints.wrapping_byte_add(0x10));
    set(actors[0], 0xd00, tints);
    set(actors[0], 0xd10, known.loaded.address(case.race));

    for address in [global::EDITORS, global::EDITORS + 8, global::VENDOR] {
        world.set_global(address, 0);
    }
    for (place, actor) in [global::TARGETS, global::TARGETS + 8, global::SPOUSE].into_iter().zip(actors) {
        let is_there = place == global::TARGETS || case.has_two;
        world.set_global(place, if is_there { actor as u64 } else { 0 });
    }
    // SAFETY: numbers in the image, which nobody else uses meanwhile.
    unsafe {
        (global::MODE as *mut u32).write(case.mode as u32);
        for place in global::PICKED {
            (place as *mut u32).write(0);
        }
        (global::MEETS_CAMERA as *mut bool).write(true);
        // The pictures of regions are there, although nobody looks into them.
        for sex in 0..2 {
            ((global::MASKS + sex * 0x18 + 0x10) as *mut u32).write(1);
        }
    }
    actors
}

/// The order of choices for both. All are in the list, except for some colors: without a place, they would come in an
/// order that says nothing.
fn any_order(world: &mut World, known: &'static Known, case: &Case, random: &mut Random) -> FormList {
    /// The default object `ChargenOptionSortedList`.
    const ORDER: usize = 0x1_459d_b3b8;

    let colors = (0..2).flat_map(|sex| &case.head(known, sex).hair_colors).map(|color| color.id);
    let is_listed = |place: usize| case.mode == Mode::Hair || place % 5 != 3;
    let colors = colors.enumerate().filter(|(place, _)| is_listed(*place)).map(|(_, color)| color);
    let mut listed: Vec<_> = colors.chain(known.forms.head_parts.iter().map(|part| part.id)).collect();
    for place in (1..listed.len()).rev() {
        listed.swap(place, random.below(place as u32 + 1) as usize);
    }
    let (order, theirs) = people::order(known, &listed);
    world.set_global(ORDER, theirs as u64);
    order
}

/// Gives some finished people looks, as well as those to choose from. The other finished ones look like everybody.
fn any_people(known: &'static Known, case: &Case, random: &mut Random) -> Vec<(Link<Person>, Looks)> {
    let mut presets = Vec::new();
    for sex in 0..2 {
        for (place, preset) in case.head(known, sex).presets.iter().enumerate() {
            let person = known.loaded.address(preset.id) as Address;
            known.become_somebody(person, case.race, sex);
            // Nobody takes over how tall they are.
            set(person, 0x284, [random.unit(), 1.0 + random.unit()]);
            if place < 6 {
                change_at_random(known, (case.race, sex), person, random);
            }
            presets.push((*preset, known.looks(person)));
        }
    }
    for place in 0..if case.has_two { 2 } else { 1 } {
        change_at_random(known, (case.race, case.sexes[place]), case.people[place], random);
        let head: Address = get(case.people[place], 0x248);
        if random.below(4) == 0 && !head.is_null() {
            // A color that is not for hair, so that the menu does not find it.
            let colors = &case.head(known, case.sexes[place]).hair_colors;
            let is_other = |color: &&f4_forms::Form<_>| colors.iter().all(|other| other.id != color.id);
            let color = known.forms.colors.iter().find(is_other).unwrap();
            set(head, 0, known.loaded.address(color.id));
        }
    }
    presets
}

/// Opens both menus for the same people.
pub fn open(world: &mut World, known: &'static Known, random: &mut Random, round: u64) -> (Ours<Engine>, Theirs, Case) {
    const CONSTRUCTOR: usize = 0x1_40b3_c330;

    let case = Case::new(known, round);
    let Case { mode, race, has_two, sexes, people, .. } = case;
    let actors = cast(world, known, &case);
    *lock(&IS_STRICT) = round % 5 == 4;
    let order = any_order(world, known, &case, random);
    *lock(&SCENE) = Some(Scene { has_bones: true, ..Scene::default() });
    let presets = any_people(known, &case, random);
    // The husband and those who were only changed have been actors, too.
    *lock(&ACTORS) = actors.map(|actor| actor as usize);
    let own_tints: Address = get(people[0], 0x300);
    if !own_tints.is_null() {
        // `BGSCharacterTint::Entries::CopyFrom`: the player has them twice.
        call!(0x1_402a_4740, (Address, Address), get(actors[0], 0xd00), own_tints);
    }

    let mappings = sexes.map(|sex| match round % 5 {
        2 => any_mapping(known, race, random),
        _ => known.mapping(race, sex).to_owned(),
    });
    people::set_mappings(known, race, [&mappings[sexes[0]], &mappings[sexes[1]]]);
    let editor = |place: usize| {
        let source = Source {
            forms: &known.forms,
            race: known.forms.races.get(race).unwrap(),
            sex: sexes[place],
            mode,
            regions: known.regions(race),
            mapping: Some(&mappings[place]),
            order: Some(&order),
            is_for_players: true,
            is_met: &people::ours_is_met,
        };
        Editor::new(Choices::new(&source), known.looks(people[place]), place == 0)
    };
    let opening = Opening { mode, people: [Some(editor(0)), has_two.then(|| editor(1))], is_female: sexes[0] == 1 };

    take_done();
    let start = Scene {
        has_bones: random.below(3) != 0,
        camera: 0.25,
        eyes: [(); 3].map(|()| random.signed_unit() * 500.0),
        angle: random.signed_unit() * 3.0,
        ..Scene::default()
    };
    *lock(&SCENE) = Some(start.clone());
    let (sin, cos) = start.angle.sin_cos();
    // `kWorld`, with its rows and a gap behind each.
    set(model(), 0x70, [[cos, sin, 0.0, 0.0], [-sin, cos, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]);
    for actor in actors {
        set(actor, 0x440, u32::from(start.has_bones) << 5);
    }

    let looks = [Some(known.looks(people[0])), has_two.then(|| known.looks(people[1])), None];
    let engine = Engine::new(opening, start, looks, sexes, presets);
    let dice = Dice::now();
    let mut ours = Ours::open(menu::kind::<Engine>(), Fit::Stretch, engine);
    assert_eq!(ours.receive(&menu::opening(mode, true).unwrap()), f4_ui::Reaction::Handled);
    dice.put_back();
    let theirs = Theirs::open(CONSTRUCTOR, 0x300, ROOT);
    assert!(!ours.engine.layers.allow_actions(Actions::POINT_OF_VIEW));
    (ours, theirs, case)
}

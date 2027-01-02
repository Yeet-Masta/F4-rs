//! The chart of perks: both menus show the same one, and do the same with it.

use std::{
    ffi::{c_char, c_void},
    sync::{Arc, Mutex},
};

use f4_core::random::Random;
use f4_forms::FormId;
use f4_ui::{
    Value,
    menu::Features,
    menus::level_up::{self, Change, Choice, Host, Level, PICTURES, Stick, Zooming},
    movie::screen::Fit,
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    stage::{
        Basics, Data, Ours, SCREEN, Theirs, action, basics, both, button_event, differences, message, note, nothing,
        reaction, read, set_frame_time, set_gamepad, take_done, with_menus, yes,
    },
    world::{Address, Given, World, call, get, lock, memory, set, text_at},
};

/// A perk with its ranks, as the test makes it up.
#[derive(Clone, Debug, Default)]
struct Perk {
    ranks: Vec<Rank>,
    /// How many ranks the player has.
    held: usize,
    row: u32,
    column: u32,
}

#[derive(Clone, Debug, Default)]
struct Rank {
    id: u32,
    name: String,
    description: String,
    level: i8,
    has_conditions: bool,
    /// Whether the conditions are true.
    is_met: bool,
}

/// What both menus are asked about.
#[derive(Clone, Debug, Default)]
struct Scene {
    perks: Vec<Perk>,
    points: u8,
    level: Level,
    attributes: [f32; 7],
    has_pictures: bool,
    is_survival: bool,
    screen: [u32; 2],
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

fn scene<R>(read: impl FnOnce(&mut Scene) -> R) -> R {
    read(lock(&SCENE).as_mut().expect("there is a scene"))
}

/// The `BGSPerk` of each rank, by its number.
static FORMS: Mutex<Vec<(u32, usize)>> = Mutex::new(Vec::new());

fn form(id: u32) -> usize {
    lock(&FORMS).iter().find(|(known, _)| *known == id).map_or(0, |(_, form)| *form)
}

/// The rank that a `BGSPerk` is, with its perk and its place there.
fn rank_of<R>(form: Address, read: impl FnOnce(&Perk, usize) -> R) -> R {
    let id: u32 = get(form, 0x14);
    scene(|scene| {
        let found = scene.perks.iter().find_map(|perk| {
            let place = perk.ranks.iter().position(|rank| rank.id == id)?;
            Some((perk, place))
        });
        let (perk, place) = found.expect("a perk of the scene");
        read(perk, place)
    })
}

/// `Actor::GetPerkRank`
extern "win64" fn has_rank(_: Address, perk: Address) -> u32 {
    rank_of(perk, |perk, place| u32::from(place < perk.held))
}

/// `BGSPerk::GetSPECIALForPerk`, where an actor value is only its column, and one more.
unsafe extern "win64" fn place_of(perk: Address, value: *mut usize, row: *mut u32) {
    rank_of(perk, |perk, _| {
        // SAFETY: the game gives places for both.
        unsafe {
            value.write(perk.column as usize + 1);
            row.write(perk.row);
        }
    });
}

/// `UIUtils::GetSPECIALIndex`
extern "win64" fn column_of(value: usize) -> u32 {
    value as u32 - 1
}

/// `TESCondition::IsTrue`
extern "win64" fn is_met(conditions: Address, _: Address, _: Address) -> bool {
    rank_of(conditions.wrapping_byte_sub(0x60), |perk, place| perk.ranks[place].is_met)
}

/// `Actor::GetLevel`
extern "win64" fn level(_: Address) -> u16 {
    scene(|scene| scene.level.number as u16)
}

/// `PlayerCharacter::GetLevelProgress` and `PlayerCharacter::GetLevelThreshold`
extern "win64" fn experience(_: Address) -> f32 {
    scene(|scene| scene.level.experience)
}
extern "win64" fn needed(_: Address) -> f32 {
    scene(|scene| scene.level.needed)
}

/// `BGSPerk::BuildDescriptionString`
extern "win64" fn describe(perk: Address, text: Address) {
    let description = rank_of(perk, |perk, place| perk.ranks[place].description.clone());
    let description = std::ffi::CString::new(description).unwrap();
    // `BSString::Set`
    call!(0x1_4004_4040, (Address, *const c_char, u32) -> bool, text, description.as_ptr(), 0);
}

/// `TESFullName::GetFullName`, whose part of the form is at 0x20.
extern "win64" fn name_of(part: Address) -> *const c_char {
    let name = rank_of(part.wrapping_byte_sub(0x20), |perk, place| perk.ranks[place].name.clone());
    std::ffi::CString::new(name).unwrap().into_raw()
}

/// `ActorValueOwner::GetBaseActorValue`
extern "win64" fn base_value(_: Address, value: usize) -> f32 {
    scene(|scene| scene.attributes[value - 1])
}

/// `TESForm::GetFormByNumericID`
extern "win64" fn find_form(id: u32) -> usize {
    form(id)
}

/// `PlayerCharacter::SelectPerk`
extern "win64" fn take(player: Address, perk: u32, ranks: u32) {
    note(format!("takes {perk} {ranks}"));
    set(player, 0xcf1, get::<u8>(player, 0xcf1).wrapping_sub(1));
}

extern "win64" fn keep_picture(_: Address) {
    note("keeps the picture");
}
extern "win64" fn raise_pipboy(_: Address) {
    note("raises the Pip-Boy");
}
extern "win64" fn stop_sound(_: Address) {
    note("stops the sound");
}
extern "win64" fn center(_: Address) {
    note("centers the mouse");
}
/// `LevelUpMenu::PlayPerkSound`
extern "win64" fn play_perk(_: Address, perk: u32) {
    note(format!("plays the perk {perk}"));
}
/// `BSAudioManager::GetSoundHandleByName`
unsafe extern "win64" fn find_sound(_: Address, _: Address, sound: *const c_char) {
    note(format!("plays {}", text_at(sound)));
}
/// `BSScaleformExternalTexture::QGamebryoTexture`
extern "win64" fn picture(_: Address) -> usize {
    scene(|scene| usize::from(scene.has_pictures))
}
/// `PlayerCharacter::GetDifficultyLevel`
extern "win64" fn difficulty(_: Address) -> u32 {
    scene(|scene| if scene.is_survival { 6 } else { 2 })
}
/// `BGSSaveLoadManager::QueueSaveLoadTask`
extern "win64" fn save(_: Address, _: u32) {
    note("saves");
}

/// Our game.
#[derive(Default)]
struct Engine {
    basics: Basics,
    scene: Scene,
    zooming: Zooming,
    sticks: Vec<Stick>,
}

basics!(Engine);

impl Engine {
    fn perk(&self, id: FormId) -> Option<(&Perk, usize)> {
        self.scene.perks.iter().find_map(|perk| {
            let place = perk.ranks.iter().position(|rank| rank.id == id.0)?;
            Some((perk, place))
        })
    }
}

impl Host for Engine {
    fn chart(&self) -> Vec<Choice> {
        let choice = |perk: &Perk| {
            let (held, count) = (perk.held, perk.ranks.len());
            // What `f4_gameplay::progress::Choice` finds out, and a test there compares.
            let looks_ahead = held != count && held != 0 && self.scene.points != 0;
            let shown = &perk.ranks[if looks_ahead { held } else { held.saturating_sub(1) }];
            let is_available = shown.is_met && i32::from(shown.level) <= self.scene.level.number as i32 && held < count;
            Choice {
                perk: FormId(perk.ranks[0].id),
                row: perk.row,
                column: perk.column,
                name: shown.name.as_str().into(),
                description: shown.description.as_str().into(),
                level: perk.ranks[0].level as u32,
                rank: held as u32,
                ranks: count as u32,
                has_requirements: shown.has_conditions,
                is_available,
                attribute: self.scene.attributes[perk.column as usize] as u32,
            }
        };
        self.scene.perks.iter().map(choice).collect()
    }

    fn describe(&self, perk: FormId, ranks: u32) -> Option<Arc<str>> {
        let (perk, place) = self.perk(perk)?;
        let last = perk.ranks.len() - 1;
        // The ranks are a circle, and no more steps are taken than there are others.
        let place = (place + last.min(ranks as usize)) % perk.ranks.len();
        Some(perk.ranks[place].description.as_str().into())
    }

    fn perk_points(&self) -> u8 {
        self.scene.points
    }

    fn level(&self) -> Level {
        self.scene.level
    }

    fn saves_by_itself(&self) -> bool {
        !self.scene.is_survival
    }

    fn has_pictures(&self) -> bool {
        self.scene.has_pictures
    }

    fn screen(&self) -> [u32; 2] {
        self.scene.screen
    }

    fn zooming(&self) -> Zooming {
        self.zooming
    }

    fn take_sticks(&mut self) -> Vec<Stick> {
        std::mem::take(&mut self.sticks)
    }

    fn play(&mut self, sound: &str) {
        self.basics.note(format!("plays {sound}"));
    }

    fn change(&mut self, change: Change) {
        let deed = match change {
            Change::Take { perk, ranks } => {
                self.scene.points = self.scene.points.wrapping_sub(1);
                format!("takes {} {ranks}", perk.0)
            }
            Change::PlayPerk(perk) => format!("plays the perk {}", perk.0),
            Change::StopPerk => "stops the sound".into(),
            // The game asks for them in another function, when the menu is drawn.
            Change::LoadPictures => return,
            Change::KeepPicture => "keeps the picture".into(),
            Change::RaisePipboy => "raises the Pip-Boy".into(),
            Change::Save { is_after_pipboy: false } => "saves".into(),
            Change::Save { is_after_pipboy: true } => "saves later".into(),
        };
        self.basics.note(deed);
    }
}

/// Makes up a player and all perks.
fn any_scene(random: &mut Random) -> Scene {
    const WORDS: [&str; 5] = ["Iron Fist", "Big Leagues", "Scrounger", "Aquaboy", "Übung"];
    /// Perks of the game, of which the movie has pictures.
    const KNOWN: [u32; 4] = [0x1_dafe, 0x2_07d1, 0x4_a09f, 0x4_a0da];

    let mut perks = Vec::new();
    for row in 0..11 {
        for column in 0..7 {
            if random.below(6) == 0 {
                continue;
            }
            let count = 1 + random.below(5) as usize;
            let first = KNOWN.get(perks.len()).copied().unwrap_or(0x10_0000 + perks.len() as u32 * 16);
            let rank = |place: usize| Rank {
                id: if place == 0 { first } else { 0x10_0000 + perks.len() as u32 * 16 + place as u32 },
                name: format!("{} {place}", WORDS[random.below(5) as usize]),
                description: match random.below(5) {
                    0 => String::new(),
                    number => format!("Level {number}\nDoes <b>more</b> at rank {place}."),
                },
                level: (place as u32 * 10 + random.below(10)) as i8,
                has_conditions: random.below(2) == 0,
                is_met: random.below(3) != 0,
            };
            let ranks: Vec<_> = (0..count).map(rank).collect();
            let held = random.below(count as u32 + 1) as usize;
            perks.push(Perk { ranks, held, row, column });
        }
    }
    Scene {
        perks,
        points: random.below(4) as u8,
        level: Level {
            number: 1 + random.below(60),
            experience: random.unit() * 300.0,
            needed: 300.0 + random.unit() * 1_000.0,
        },
        attributes: std::array::from_fn(|_| (random.below(12)) as f32 + 0.5),
        has_pictures: false,
        is_survival: random.below(3) == 0,
        // The last one is nearly 16 to 10.
        screen: [[1920, 1080], [1920, 1200], [1281, 800]][random.below(3) as usize],
    }
}

/// Gives the game the perks of a scene.
fn make_forms(scene: &Scene) -> Address {
    let (form_table, name_table) = (memory(0x400), memory(0x100));
    set(name_table, 0x40, name_of as *const c_void);
    let mut forms = Vec::new();
    for perk in &scene.perks {
        let addresses: Vec<_> = perk.ranks.iter().map(|_| memory(0x100)).collect();
        for (place, (rank, form)) in perk.ranks.iter().zip(&addresses).enumerate() {
            set(*form, 0, form_table);
            set(*form, 0x14, rank.id);
            set(*form, 0x1a, 0x5f_u8);
            set(*form, 0x20, name_table);
            set(*form, 0x59, rank.level);
            set(*form, 0x60, usize::from(rank.has_conditions));
            set(*form, 0x80, addresses[(place + 1) % addresses.len()]);
            forms.push((rank.id, *form as usize));
        }
    }
    // Only the first rank of each is in the list. Which of them counts is compared in `progress`.
    let first: Vec<_> = scene.perks.iter().map(|perk| forms.iter().find(|form| form.0 == perk.ranks[0].id)).collect();
    let (data, list) = (memory(0x1000), memory(8 * first.len().max(1)));
    for (place, form) in first.into_iter().enumerate() {
        set(list, place * 8, form.unwrap().1);
    }
    set(data, 0x950, list);
    set(data, 0x960, scene.perks.len() as u32);
    *lock(&FORMS) = forms;
    data
}

/// Runs something with the game's menu and everything around it made up.
fn with_world(action: impl FnOnce(&mut World)) {
    with_menus(
        [
            (0x1_40da_6600, has_rank as *const c_void),
            (0x1_4057_1690, place_of as *const c_void),
            (0x1_412c_1500, column_of as *const c_void),
            (0x1_4072_af80, is_met as *const c_void),
            (0x1_40d7_9e90, level as *const c_void),
            (0x1_40ea_18b0, experience as *const c_void),
            (0x1_40ea_19d0, needed as *const c_void),
            (0x1_4057_1290, describe as *const c_void),
            (0x1_4015_2c90, find_form as *const c_void),
            (0x1_40e9_eb70, take as *const c_void),
            (0x1_40cf_1130, keep_picture as *const c_void),
            (0x1_40c1_f950, raise_pipboy as *const c_void),
            (0x1_41ac_8110, stop_sound as *const c_void),
            (0x1_41ac_8040, nothing as *const c_void),
            (0x1_41ac_a530, find_sound as *const c_void),
            (0x1_41ac_9a70, nothing as *const c_void),
            (0x1_40b3_98d0, play_perk as *const c_void),
            (0x1_4211_3b70, center as *const c_void),
            (0x1_4211_4570, picture as *const c_void),
            (0x1_40eb_06b0, difficulty as *const c_void),
            (0x1_40cf_1220, save as *const c_void),
            // `BGSPerk::IsPerkAttainable` and `BGSPerk::GetIsPlayable`
            (0x1_4057_0ef0, yes as *const c_void),
            (0x1_4057_0ea0, yes as *const c_void),
            // Who listens to new perks.
            (0x1_4056_f2d0, nothing as *const c_void),
            (0x1_4056_f300, nothing as *const c_void),
        ],
        || {
            let mut world = World::new(Given::default());
            let values = memory(0x40);
            set(values, 0x18, base_value as *const c_void);
            set(world.player, 0x58, values);
            // `PipboyManager`
            world.set_global(0x1_459d_9dd0, memory(0x200) as u64);
            action(&mut world);
        },
    );
}

const CONSTRUCTOR: usize = 0x1_40b3_8060;
const ROOT: &str = "root1.Menu_mc";

fn open(world: &mut World, scene: Scene) -> (Ours<Engine>, Theirs) {
    /// `TESDataHandler`
    const DATA: usize = 0x1_458c_f080;

    world.set_global(DATA, make_forms(&scene) as u64);
    set(world.player, 0xcf1, scene.points);
    set(SCREEN as Address, 0, scene.screen);
    *lock(&SCENE) = Some(scene.clone());
    take_done();
    let mut theirs = None;
    let engine = Engine { scene, ..Engine::default() };
    let dice = super::stage::Dice::now();
    let ours = Ours::open(level_up::kind::<Engine>(), Fit::ShowAll, engine);
    dice.put_back();
    theirs.replace(Theirs::open(CONSTRUCTOR, 0x200, ROOT));
    (ours, theirs.unwrap())
}

fn tell(theirs: &Theirs, kind: u32, data: &Data) -> u32 {
    call!(0x1_40b3_84e0, (Address, Address) -> u32, theirs.menu, message("LevelUpMenu", kind, data))
}

fn ours_of(kind: MessageKind, data: &Data) -> Message {
    let payload = match data {
        Data::Nothing => Payload::None,
        Data::Text(text) => Payload::Text((*text).into()),
        Data::Bool(is) => Payload::Bool(*is),
    };
    Message { menu: f4_core::name::Name::new("LevelUpMenu"), kind, payload }
}

/// Gives both menus the same message, and compares their answers.
fn give(ours: &mut Ours<Engine>, theirs: &mut Theirs, kind: (u32, MessageKind), data: &Data) {
    let message = ours_of(kind.1, data);
    let (ours, theirs) = both(ours, theirs, |ours| ours.receive(&message), |theirs| tell(theirs, kind.0, data));
    assert_eq!(ours, reaction(theirs), "{message:?}");
}

/// Lets a frame pass in both.
fn frame(ours: &mut Ours<Engine>, theirs: &mut Theirs, seconds: f32) {
    set_frame_time(seconds);
    both(
        ours,
        theirs,
        |ours| ours.advance(seconds),
        |theirs| call!(0x1_40b3_8730, (Address, f32, u64), theirs.menu, seconds, 0),
    );
}

const SHOW: (u32, MessageKind) = (1, MessageKind::Show);
const HIDE: (u32, MessageKind) = (3, MessageKind::Hide);
const UPDATE: (u32, MessageKind) = (0, MessageKind::Update);

/// Does one random thing in both menus, and says what.
fn step(world: &World, ours: &mut Ours<Engine>, theirs: &mut Theirs, random: &mut Random) -> String {
    const KEYS: [&str; 7] = ["Accept", "Cancel", "PrevPerk", "NextPerk", "LShoulder", "RShoulder", "XButton"];

    let input = theirs.menu.wrapping_byte_add(0x10);
    match random.below(16) {
        0..4 => {
            let seconds = [0.0, 0.016, 0.033, 0.2][random.below(4) as usize];
            frame(ours, theirs, seconds);
            format!("{seconds} seconds")
        }
        4..8 => {
            let name = match random.below(10) {
                0..3 => "ZoomIn",
                3..6 => "ZoomOut",
                _ => KEYS[random.below(7) as usize],
            };
            let value = [0.0, 1.0][random.below(2) as usize];
            let held = [0.0, 0.0, 0.4, -1.0][random.below(4) as usize];
            let pressed = action(name, value, held);
            // Zooming waits for the next frame in ours, so both get one at once.
            set_frame_time(0.03);
            let event = button_event(&pressed);
            // `LevelUpMenu::ShouldHandleEvent` and `LevelUpMenu::HandleEvent`
            let give = |_: &mut Theirs| {
                if call!(0x1_40b3_8c40, (Address) -> bool, input) {
                    call!(0x1_40b3_8cd0, (Address, Address), input, event);
                }
                get::<u32>(event, 0x24) == 2
            };
            let (ours_took, theirs_took) = both(ours, theirs, |ours| ours.act(&pressed), give);
            assert_eq!(ours_took, theirs_took, "{pressed:?}");
            frame(ours, theirs, 0.03);
            format!("{pressed:?}")
        }
        8..10 => {
            let stick = [(); 2].map(|()| random.signed_unit());
            let is_left = random.below(2) == 0;
            let event = memory(0x80);
            set(event, 0x20, 3_u32);
            set(event, 0x30, if is_left { 11_u32 } else { 12 });
            set(event, 0x38, stick);
            set_frame_time(0.03);
            ours.engine.sticks.push(if is_left { Stick::Left(stick) } else { Stick::Right(stick) });
            if call!(0x1_40b3_8c40, (Address) -> bool, input) {
                call!(0x1_40b3_8c70, (Address, Address), input, event);
            }
            frame(ours, theirs, 0.03);
            format!("the stick {stick:?}, {is_left}")
        }
        10 => {
            // Somebody else gives or takes points and ranks.
            let points = random.below(4) as u8;
            ours.engine.scene.points = points;
            set(world.player, 0xcf1, points);
            for perk in &mut ours.engine.scene.perks {
                if random.below(4) == 0 {
                    perk.held = random.below(perk.ranks.len() as u32 + 1) as usize;
                }
            }
            let perks = ours.engine.scene.perks.clone();
            scene(|scene| scene.perks = perks);
            give(ours, theirs, UPDATE, &Data::Text("RefreshMenu"));
            "other perks".into()
        }
        11 => {
            give(ours, theirs, UPDATE, &Data::Text("SomethingElse"));
            "another message".into()
        }
        12 => {
            ours.engine.scene.has_pictures = true;
            scene(|scene| scene.has_pictures = true);
            "the pictures are there".into()
        }
        13 => {
            let uses_gamepad = random.below(2) == 0;
            ours.engine.basics.uses_gamepad = uses_gamepad;
            set_gamepad(uses_gamepad);
            "another device".into()
        }
        _ => {
            let (function, arguments) = any_call(ours, random);
            let (ours, theirs) =
                both(ours, theirs, |ours| ours.call(function, &arguments), |theirs| theirs.call(function, &arguments));
            assert_eq!(ours, theirs, "{function}{arguments:?}");
            format!("{function}{arguments:?}")
        }
    }
}

/// Something that the movie of a mod could call.
fn any_call(ours: &Ours<Engine>, random: &mut Random) -> (&'static str, Vec<Value>) {
    let perks = &ours.engine.scene.perks;
    let perk = &perks[random.below(perks.len() as u32) as usize];
    let id = Value::Unsigned(perk.ranks[random.below(perk.ranks.len() as u32) as usize].id);
    match random.below(8) {
        0 => ("PlaySound", vec!["UIMenuOK".into()]),
        1 => ("PlayZoomSound", vec![]),
        2 => ("PlayPerkSound", vec![id]),
        3 => ("StopPerkSound", vec![]),
        4 => ("GetPerkInfoByRank", vec![id, f64::from(random.below(7)).into()]),
        5 => ("SelectPerk", vec![id, Value::Integer(random.below(5) as i32)]),
        6 => ("onGridAddedToStage", vec![]),
        _ => ("CloseMenu", vec![]),
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn both_menus_show_and_sell_the_same_perks() {
    with_world(|world| {
        let (mut taken, mut saved) = (0, 0);
        for round in 0..24 {
            let random = &mut Random::new(round);
            set_gamepad(false);
            let (mut ours, mut theirs) = open(world, any_scene(random));
            give(
                &mut ours,
                &mut theirs,
                SHOW,
                &[Data::Nothing, Data::Bool(true), Data::Bool(false)][round as usize % 3],
            );
            for number in 0..60 {
                let what = step(world, &mut ours, &mut theirs, random);
                let where_it_is = format!("round {round}, step {number}: {what}");
                let (mut done, expected) = (ours.engine.basics.take_done(), take_done());
                // Ours centers the mouse itself.
                if what.starts_with("onGridAddedToStage") {
                    done.deeds.push("centers the mouse".into());
                }
                assert_eq!(done, expected, "{where_it_is}");
                assert_eq!(ours.engine.scene.points, get::<u8>(world.player, 0xcf1), "{where_it_is}");
                // This takes most of the time, and what differs once stays so.
                if number % 5 == 4 {
                    let different = differences(&read(&mut ours.movie), &read(&mut theirs.movie));
                    assert!(different.is_empty(), "{where_it_is}: {different:#?}");
                }
                taken += usize::from(what.starts_with("SelectPerk"));
            }
            saved += close(&mut ours, &mut theirs, random);
        }
        assert!(taken > 20 && saved > 5, "{taken} perks, {saved} saves");
    });
}

/// Closes both. The game saves when the menu is gone, and ours when it closes.
fn close(ours: &mut Ours<Engine>, theirs: &mut Theirs, random: &mut Random) -> usize {
    // A key for zooming that is down would be so in the next menu of the game, too.
    for key in ["ZoomIn", "ZoomOut"] {
        let event = button_event(&action(key, 0.0, 1.0));
        call!(0x1_40b3_8cd0, (Address, Address), theirs.menu.wrapping_byte_add(0x10), event);
    }
    let data = match random.below(4) {
        0 => Data::Nothing,
        1 => Data::Text("ClosingAllMenus"),
        2 => Data::Text("Other"),
        _ => Data::Bool(true),
    };
    let is_from_pipboy = get::<u8>(theirs.menu, 0x189) != 0;
    give(ours, theirs, HIDE, &data);
    assert_eq!(ours.behavior.features.contains(Features::STAYS), get::<u32>(theirs.menu, 0x58) & 2 != 0);
    let manager = World::pipboy();
    set(manager, 0x1e1, 0_u8);
    // `LevelUpMenu::~LevelUpMenu` stops the sound no more, as the menu is closed.
    call!(0x1_40b3_8350, (Address), theirs.menu);
    if get::<u8>(manager, 0x1e1) != 0 {
        assert!(is_from_pipboy);
        note("saves later");
    }
    let (done, expected) = (ours.engine.basics.take_done(), take_done());
    assert_eq!(done, expected, "{data:?}");
    done.deeds.iter().filter(|deed| deed.starts_with("saves")).count()
}

impl World {
    fn pipboy() -> Address {
        // SAFETY: a pointer in the image, which `with_world` has set.
        unsafe { *(0x1_459d_9dd0 as *const Address) }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_chart_is_the_same_kind_of_menu() {
    with_world(|world| {
        let (ours, theirs) = open(world, any_scene(&mut Random::new(1)));
        assert_eq!(ours.behavior.features - Features::HAS_BUTTONS, theirs.features());
        assert_eq!(ours.behavior.depth, theirs.depth());
    });
}

/// The names and files of the pictures are in the game's own function, as plain texts.
#[test]
#[ignore = "needs the game's executable"]
fn the_pictures_have_the_names_of_the_game() {
    let _game = f4_oracle::game::game();
    // The code of `LevelUpMenu::InitTextures`, which has the addresses of the texts.
    let code = 0x1_40b3_8fb0_usize..0x1_40b3_9340;
    let texts: Vec<_> = code
        .filter_map(|at| {
            // SAFETY: code of the image, as bytes.
            let (start, distance) = unsafe { (*(at as *const [u8; 3]), ((at + 3) as *const i32).read_unaligned()) };
            // `lea` of an address that is relative to the next instruction, into any register.
            let is_address = matches!(start, [0x48 | 0x4c, 0x8d, mode] if mode & 0xc7 == 5);
            let address = (at + 7).wrapping_add_signed(distance as isize);
            (is_address && (0x1_42c1_8000..0x1_4379_0000).contains(&address)).then(|| text_at(address as *const c_char))
        })
        .collect();
    for picture in PICTURES {
        assert!(texts.iter().any(|text| text == picture.name), "{picture:?} in {texts:?}");
        assert!(texts.iter().any(|text| text == picture.file), "{picture:?} in {texts:?}");
    }
}

//! Everything that the HUD shows, found out in one frame: `HUDDataModel::UpdateHUDModels`.

use std::{
    cell::RefCell,
    ffi::c_void,
    sync::{Arc, Mutex},
};

use f4_forms::{FormId, equipment::WeaponKind};
use f4_oracle::game::game;
use f4_platform::input::controls::Context;
use f4_ui::{
    buttons::Request as BarRequest,
    hud::{
        self, Place,
        ammo::{Ammunition, ChosenAmmunition, HeldWeapon, ThrowableKind, Throwables},
        compass::Surroundings,
        crosshair::{Aim, IsCrime},
        effects::{Cause, ShownEffect, Urgency},
        facts::{Deed, Facts, Present, Senses},
        indicators::{Blow, Car, Charge, Danger},
        markers::{Icon, Target, Viewer},
        messages::Note,
        meters::target::{self, AimTarget, Person},
        modes::Mode,
        notifications::{Effect, Help},
        panel::Moment,
        quick_container::{self, Inventory, Kind, Now, Picked, opening::Candidate},
        radiation::{Change, Radiation, RadiationShare, RadiationSources, Source, Tick},
        rollover::{
            self,
            command::{Errand, Words},
            sight::{Found, Player, Sight, Target as Seen},
        },
        subtitles::{self, Dialogue, Importance, Line, Presence},
        values::survival::Delay,
        widgets::{Condition, Explosive, ExplosiveKind, Explosives, Face, Hit, Hits, Limbs},
    },
    items::{
        list::{Entry, List},
        shown::Shown,
    },
    menus::{
        lock::BarHost,
        message_parts::Basics,
        prompt::choices::{self, Choice, Choices, Slot},
    },
    names::Named,
    objects::color::GameColors,
    pipboy::person::effects::EffectKey,
};
use f4_world::{Message, Reference, ReferenceKey, References};
use glam::Vec3;

use super::{
    movie::Engine,
    player::Replaced,
    world::{Address, call, lock, memory, set},
};

/// What finds something out, in the order of the game's functions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Model {
    List,
    Prompt,
    Target,
    Radiation,
    Explosives,
    Hits,
    Ammunition,
    Messages,
    Perks,
    News,
    Effects,
    Condition,
    Compass,
}

static CALLS: Mutex<Vec<Model>> = Mutex::new(Vec::new());

macro_rules! recorders {
    ($($name:ident: $model:ident),*) => {$(
        extern "win64" fn $name(_: Address) {
            lock(&CALLS).push(Model::$model);
        }
    )*};
}
recorders!(list: List, prompt: Prompt, target: Target, radiation: Radiation, explosives: Explosives, hits: Hits, ammunition: Ammunition,
    messages: Messages, perks: Perks, news: News, effects: Effects, condition: Condition, compass: Compass);

extern "win64" fn nothing() {}

/// Somebody, who stands in the north, and for whom everything is made up so that each part of the HUD has something to show.
struct World {
    somebody: ReferenceKey,
    present: Present,
    asked: RefCell<Vec<Model>>,
    /// A container in front of the player, if there is one.
    container: Option<Picked>,
    /// What a perk offers.
    choices: Choices<u32>,
    words: Words,
}

impl World {
    fn new() -> Self {
        let somebody = References::default().add(Reference::object(FormId(1))).unwrap();
        let mut present = Present {
            moment: Moment { milliseconds: 5_000, seconds: 0.033, player_is_dead: false },
            radiation: 250.0,
            condition: Condition { limbs: Limbs::LEFT_ARM, face: Face::HURT },
            is_in_dialogue: true,
            ..Present::default()
        };
        present.vitals.level = 7;
        Self {
            somebody,
            present,
            asked: RefCell::default(),
            container: None,
            choices: Choices::default(),
            words: Words::default(),
        }
    }

    /// Takes note of a question, once if the same comes again and again.
    fn note(&self, model: Model) {
        let mut asked = self.asked.borrow_mut();
        if asked.last() != Some(&model) {
            asked.push(model);
        }
    }
}

impl target::People for World {
    fn exists(&self, key: ReferenceKey) -> bool {
        self.note(Model::Target);
        key == self.somebody
    }

    fn person(&self, _: ReferenceKey) -> Option<Person> {
        Some(Person {
            name: "Raider".into(),
            health: 0.5,
            level: 20,
            offset: Vec3::Y,
            is_dead: false,
            is_hostile: true,
            fights_player: true,
            is_speaker: false,
            scene_has_player: false,
            is_legendary: false,
            is_down: false,
            is_teammate: false,
            is_commanded: false,
            does_favors: false,
        })
    }
}

impl subtitles::People for World {
    fn presence(&self, _: ReferenceKey) -> Presence {
        Presence::At(100.0)
    }

    fn name_of_record(&self, _: FormId) -> Option<Arc<str>> {
        None
    }

    fn short_name(&self, _: ReferenceKey) -> Option<Arc<str>> {
        None
    }

    fn shown_name(&self, _: ReferenceKey) -> Arc<str> {
        "Codsworth".into()
    }
}

/// A container that has nothing in it.
impl Inventory for World {
    fn add_dropped(&mut self, _: ReferenceKey) -> bool {
        false
    }

    fn remove_dropped(&mut self, _: ReferenceKey) {}

    fn list(&mut self, _: ReferenceKey, _: &mut List) {}

    fn show(&self, _: ReferenceKey, _: &Entry) -> Option<Shown> {
        None
    }

    fn has_any(&self, _: ReferenceKey) -> bool {
        false
    }

    fn count(&self, _: ReferenceKey, _: &Entry) -> u32 {
        0
    }

    fn lying(&self, _: ReferenceKey, _: &Entry) -> Option<FormId> {
        None
    }

    fn steal_value(&self, _: ReferenceKey, _: &Entry, _: u32) -> u32 {
        0
    }

    fn best_core(&self) -> Option<(FormId, u16)> {
        None
    }

    fn has_core(&self, _: ReferenceKey) -> bool {
        false
    }
}

impl Senses for World {
    type Source = u32;

    fn picked(&self) -> Option<Picked> {
        self.note(Model::List);
        self.container.clone()
    }

    fn now(&self) -> Now {
        Now { may_press: true, may_use: true, ..Now::default() }
    }

    fn things(&mut self) -> &mut dyn Inventory {
        self
    }

    fn choices(&self) -> &Choices<u32> {
        &self.choices
    }

    fn sight(&self) -> Sight<'_, u32> {
        self.note(Model::Prompt);
        let errand = Errand { is_crime: true, ..Errand::default() };
        let target = Seen { name: "Safe".into(), text: "Safe\nSteal".into(), errand, ..Seen::default() };
        Sight {
            found: Found { hand: Some(self.somebody), is_for_player: true, ..Found::default() },
            target: Some(target),
            player: Player { may_press: true, may_use: true, ..Player::default() },
            buttons: None,
            choices: &[],
            door: None,
            is_companion_menu_open: false,
            is_suppressed: false,
            shows_contents: false,
            words: &self.words,
        }
    }

    fn present(&self) -> Present {
        self.present
    }

    fn source(&self, _: EffectKey) -> Option<Source> {
        self.note(Model::Radiation);
        Some(Source { magnitude: 3.0, is_first: true, second_weight: None, is_active: true })
    }

    fn charges(&self) -> Vec<Charge> {
        self.note(Model::Explosives);
        let position = Vec3::X * 50.0;
        vec![Charge { position, is_mine: true, reach: Some(100.0), seconds_left: 1.0, is_harmless: false }]
    }

    fn cars(&self) -> Vec<Car> {
        vec![Car { reference: self.somebody, position: Vec3::X * 90.0, health: 20.0, full_health: 40 }]
    }

    fn seconds_left(&self, danger: &Danger) -> Option<f32> {
        (danger.car == self.somebody && danger.health == 50).then_some(1.0)
    }

    fn position_of(&self, _: ReferenceKey) -> Option<Vec3> {
        self.note(Model::Hits);
        Some(Vec3::X)
    }

    fn held_weapon(&self) -> Option<HeldWeapon> {
        self.note(Model::Ammunition);
        let chosen = ChosenAmmunition { loaded: 12, carried: 30, has_charge: false, stays_in_weapon: false };
        Some(HeldWeapon { kind: WeaponKind::Gun, is_endless: false, takes_playable: Some(true), chosen: Some(chosen) })
    }

    fn throwables(&self) -> Option<Throwables> {
        Some(Throwables { kind: ThrowableKind::Mine, count: 2 })
    }

    fn next_help(&mut self) -> Option<Arc<str>> {
        self.note(Model::News);
        Some("Press E.".into())
    }

    fn shown_effects(&self) -> Vec<ShownEffect> {
        self.note(Model::Effects);
        vec![ShownEffect { icon: 9, cause: Cause::Addiction, is_detrimental: true }]
    }

    fn surroundings(&self) -> Surroundings<'_> {
        self.note(Model::Compass);
        let position = Vec3::Y * 700.0;
        let marker = Target { reference: self.somebody, position, shown_at: position, is_passage: false };
        Surroundings {
            viewer: Viewer { position: Vec3::ZERO, north: 0.0 },
            quests: &[],
            is_building: false,
            is_inside: false,
            is_survival: false,
            places: &[],
            enemies: &[],
            homing: None,
            player_marker: Some(marker),
            power_armor: None,
        }
    }
}

/// Facts of a player whom somebody hits, who gets radiation, and who aims.
fn facts(world: &World) -> Facts {
    let mut facts = Facts::default();
    facts.settings.ticking = f4_ui::hud::radiation::Ticking::new("1,5");
    facts.settings.reading.dialogue = true;
    facts.modes.tell(vec![Mode::All]);
    facts.targets.aim.tell(AimTarget(world.somebody));
    let source = Source { magnitude: 3.0, is_first: true, second_weight: None, is_active: true };
    facts.change_effect(EffectKey(4), &source, false, Change::Began);
    facts.hit(&Blow { attacker: Some(world.somebody), damage: 1.0, is_on_screen: false });
    facts
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_is_found_out_first() {
    let mut game = game();
    // SAFETY: the signatures of the functions, but for arguments that nobody looks at. The last one takes over the result
    // of the one for the condition.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_40a9_03a0, list as *const c_void),
                (0x1_40ab_6bc0, prompt as *const _),
                // What comes before both, as there are no buttons.
                (0x1_40ab_6aa0, nothing as *const _),
                (0x1_40ad_9b30, target as *const _),
                (0x1_40aa_a390, radiation as *const _),
                (0x1_40a3_0ba0, explosives as *const _),
                (0x1_40a2_6f60, hits as *const _),
                (0x1_40a1_9bf0, ammunition as *const _),
                (0x1_40a4_8bf0, messages as *const _),
                (0x1_40a7_aee0, perks as *const _),
                (0x1_40a6_5430, news as *const _),
                (0x1_40a0_a2c0, effects as *const _),
                (0x1_40bc_4880, condition as *const _),
                (0x1_40a5_1c40, compass as *const _),
                (0x1_40a6_28e0, nothing as *const _),
            ],
        )
    };
    let (rollover, models) = (memory(0x13a0), memory(0x13a0));
    let frame = || {
        // `HUDDataModel::PerformInputProcessing`, which comes after the controls were read
        call!(0x1_40a5_1c10, (Address, Address), rollover, std::ptr::null_mut());
        call!(0x1_40a5_1b60, (Address), models);
        std::mem::take(&mut *lock(&CALLS))
    };
    lock(&CALLS).clear();
    // The player looks at something else.
    set(rollover, 0x18 + 0x2b2, true);
    let theirs = [(); 2].map(|()| frame());
    assert_eq!(theirs.each_ref().map(Vec::len), [13, 11]);

    let mut world = World::new();
    let mut facts = facts(&world);
    for theirs in theirs {
        world.asked.borrow_mut().clear();
        // Nobody asks for a hit twice.
        facts.hit(&Blow { attacker: Some(world.somebody), damage: 1.0, is_on_screen: false });
        facts.update(&mut world);
        // Messages, the Vault Boy and the condition ask for nothing.
        let silent = [Model::Messages, Model::Perks, Model::Condition];
        let theirs: Vec<_> = theirs.into_iter().filter(|model| !silent.contains(model)).collect();
        assert_eq!(*world.asked.borrow(), theirs);
    }
}

#[test]
fn each_place_of_the_movie_has_a_part() {
    let made: Vec<_> = hud::parts::<Engine>().into_iter().map(|(place, _)| place).collect();
    assert_eq!(made.len(), Place::ALL.len());
    assert!(Place::ALL.iter().all(|place| made.contains(place)), "{made:?}");
}

/// A container that the player can use.
fn safe(key: ReferenceKey) -> Picked {
    Picked {
        container: key,
        inventory: key,
        name: "Safe".into(),
        kind: Kind::Loot,
        candidate: Candidate { has_container: true, is_near: true, ..Candidate::default() },
        is_locked: false,
        is_inventory_locked: false,
        is_actor: false,
        is_useless_in_fight: false,
        has_ingredients: false,
    }
}

/// What the HUD shows follows from what the player looks at, and nobody asks for that without a reason.
#[test]
fn a_list_comes_before_the_prompt() {
    let mut world = World::new();
    let mut facts = facts(&world);
    let asks = |facts: &mut Facts, world: &mut World| {
        world.asked.borrow_mut().clear();
        let deeds = facts.update(world);
        (world.asked.borrow().contains(&Model::List), deeds)
    };
    let prompt = |facts: &Facts| facts.finder.prompt.get().map(|prompt| (prompt.name.clone(), prompt.button.clone()));
    let stealing = Some(("Safe".to_owned(), "Steal".to_owned()));

    assert!(asks(&mut facts, &mut world).0);
    assert_eq!(prompt(&facts), stealing);
    assert_eq!(facts.finder.is_crime.get(), Some(&IsCrime(true)));
    assert_eq!(facts.finder.aim.get(), Some(&Aim::Activate));

    // A container gets open, which the facts only learn if somebody says so.
    world.container = Some(safe(world.somebody));
    assert!(!asks(&mut facts, &mut world).0);
    assert_eq!(prompt(&facts), stealing);
    facts.look_again();
    let (has_asked, deeds) = asks(&mut facts, &mut world);
    assert!(has_asked);
    assert_eq!(&*facts.keeper.contents.get().unwrap().name, "Safe");
    assert_eq!((prompt(&facts), facts.finder.aim.get()), (None, Some(&Aim::Activate)), "the list says it all");
    assert_eq!(deeds[0], Deed::List(quick_container::Deed::SetListShown(true)));

    // In the Pip-Boy there is neither. In power armor there is, although health and others are hidden.
    facts.modes.tell(vec![Mode::All, Mode::Pipboy]);
    assert!(asks(&mut facts, &mut world).0);
    assert_eq!((facts.keeper.contents.get(), prompt(&facts)), (None, None));
    assert!(!asks(&mut facts, &mut world).0);
    facts.modes.tell(vec![Mode::All, Mode::PowerArmor]);
    assert!(asks(&mut facts, &mut world).0);
    assert!(facts.keeper.contents.get().is_some());
}

/// A HUD that opens again shows everything anew.
#[test]
fn the_hud_opens_and_the_player_looks_again() {
    let mut world = World::new();
    let mut engine = Engine::default();
    engine.facts.update(&mut world);
    hud::Host::hud_opened(&mut engine);
    world.asked.borrow_mut().clear();
    engine.facts.update(&mut world);
    assert_eq!(world.asked.borrow()[..2], [Model::List, Model::Prompt]);
}

/// Nobody hears of the menu for more choices.
struct Silent;

impl BarHost for Silent {
    fn colors(&self) -> GameColors {
        GameColors::default()
    }

    fn ask_bar(&mut self, _: BarRequest) {}
}

impl Basics for Silent {
    fn send(&mut self, _: Message) {}

    fn play(&mut self, _: &str) {}
}

/// What perks offer stands on the buttons of both, and the prompt has the first of two.
#[test]
fn what_perks_offer_reaches_the_list_and_the_prompt() {
    let mut world = World::new();
    let offer = |slot| {
        let text = match slot {
            Slot::A => "Talk",
            Slot::X => "Hotwire",
            Slot::B | Slot::Y => return None,
        };
        Some(Choice { slot, text: text.into(), is_enabled: true, source: 7 })
    };
    world.choices.look(true, choices::Situation::default(), offer, &mut Silent);
    let mut facts = facts(&world);
    let deeds = facts.update(&mut world);
    let prompt = facts.finder.prompt.get().unwrap();
    assert_eq!([&*prompt.name, &prompt.button, &prompt.second_button], ["Safe", "Talk", "Hotwire"]);
    assert_eq!(deeds[0], Deed::Prompt(rollover::Told::AddKeys(Context::SecondActivate)));

    // The list has room for the second one only.
    world.container = Some(safe(world.somebody));
    facts.look_again();
    let deeds = facts.update(&mut world);
    let of_list = deeds.iter().rposition(|deed| matches!(deed, Deed::List(_))).unwrap();
    assert_eq!(deeds[of_list + 1], Deed::Prompt(rollover::Told::RemoveKeys(Context::SecondActivate)));
    let contents = facts.keeper.contents.get().unwrap();
    assert_eq!((&*contents.perk_button, contents.is_perk_enabled), ("Hotwire", true));
}

/// Each answer arrives where the HUD looks for it.
#[test]
fn each_part_of_the_hud_gets_its_value() {
    let mut world = World::new();
    let mut facts = facts(&world);
    facts.note(Note::new("Saved"));
    facts.say(
        Line { speaker: world.somebody, text: "Mum!".into(), importance: Importance::Usual, named_after: None },
        Dialogue::WithSpeaker,
    );
    facts.difficulty.announce(&Delay { frames: 1 });
    let deeds = facts.update(&mut world);

    assert_eq!(facts.present, world.present);
    let enemy = facts.chooser.shown.get().unwrap();
    assert_eq!((&*enemy.name, enemy.percent, enemy.is_strong), ("Raider", 50.0, true));
    assert_eq!(facts.exposure.radiation.get(), Some(&Radiation(3.0)));
    assert_eq!(facts.exposure.share.get(), Some(&RadiationShare(0.25)));
    assert_eq!(facts.exposure.sources.get(), Some(&RadiationSources(1)));
    let explosive = |kind| Explosive { kind, angle: 0.0 };
    let explosives = [ExplosiveKind::Mine, ExplosiveKind::Car].map(explosive).to_vec();
    assert_eq!(facts.explosives.get(), Some(&Explosives(explosives)));
    assert_eq!(facts.hits.get(), Some(&Hits(vec![Hit { angle: 0.0, is_new: true }])));
    assert_eq!(facts.supply.ammunition.get(), Some(&Ammunition { loaded: 12, reserve: 18 }));
    assert_eq!(facts.supply.throwables.get(), Some(&Throwables { kind: ThrowableKind::Mine, count: 2 }));
    assert_eq!(facts.told.notifications.help().get(), Some(&Help("Press E.".into())));
    assert_eq!(&*facts.told.subtitles.shown().get().unwrap().speaker, "Codsworth");
    assert_eq!(facts.icons.get().unwrap().iter().collect::<Vec<_>>(), [(9, Urgency::High)]);
    assert_eq!(facts.condition.get(), Some(&world.present.condition));
    assert_eq!(facts.nearby.markers.iter().map(|marker| marker.icon).collect::<Vec<_>>(), [Icon::PlayerSet]);
    let sound =
        deeds.iter().find_map(|deed| if let Deed::Tick(Tick::Play(sound)) = deed { Some(*sound) } else { None });
    assert_eq!(sound.unwrap().to_string(), "UIPipboyRadiationBSD");
    assert_eq!(deeds[0], Deed::TellDifficulty);
    assert_eq!(&*facts.finder.prompt.get().unwrap().button, "Steal");
    assert!(!deeds.contains(&Deed::News(Effect::RemindOfLevel)), "help is there");

    // In power armor all menus have another color, and radiation from around counts for more.
    let usual = facts.colors;
    world.present.player.wears_power_armor = true;
    facts.update(&mut world);
    assert_ne!(facts.colors.hud, usual.hud);
    assert_eq!(facts.exposure.radiation.get(), Some(&Radiation(15.0)));
}

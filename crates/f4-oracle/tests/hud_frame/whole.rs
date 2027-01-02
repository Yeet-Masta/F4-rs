//! Everything that the HUD shows, found out in one frame: `HUDDataModel::UpdateHUDModels`.

use std::{
    cell::RefCell,
    ffi::c_void,
    sync::{Arc, Mutex},
};

use f4_forms::{FormId, equipment::WeaponKind};
use f4_oracle::game::game;
use f4_ui::{
    hud::{
        self, Place,
        ammo::{Ammunition, ChosenAmmunition, HeldWeapon, ThrowableKind, Throwables},
        compass::Surroundings,
        effects::{Cause, ShownEffect, Urgency},
        facts::{Deed, Facts, Present, Senses},
        indicators::{Blow, Car, Charge, Danger},
        markers::{Icon, Target, Viewer},
        messages::Note,
        meters::target::{self, AimTarget, Person},
        modes::Mode,
        notifications::{Effect, Help},
        panel::Moment,
        radiation::{Change, Radiation, RadiationShare, RadiationSources, Source, Tick},
        subtitles::{self, Dialogue, Importance, Line, Presence},
        values::survival::Delay,
        widgets::{Condition, Explosive, ExplosiveKind, Explosives, Face, Hit, Hits, Limbs},
    },
    names::Named,
    pipboy::person::effects::EffectKey,
};
use f4_world::{Reference, ReferenceKey, References};
use glam::Vec3;

use super::{
    movie::Engine,
    player::Replaced,
    world::{Address, call, lock, memory},
};

/// What finds something out, in the order of the game's functions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Model {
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
recorders!(target: Target, radiation: Radiation, explosives: Explosives, hits: Hits, ammunition: Ammunition,
    messages: Messages, perks: Perks, news: News, effects: Effects, condition: Condition, compass: Compass);

extern "win64" fn nothing() {}

/// Somebody, who stands in the north, and for whom everything is made up so that each part of the HUD has something to show.
struct World {
    somebody: ReferenceKey,
    present: Present,
    asked: RefCell<Vec<Model>>,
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
        Self { somebody, present, asked: RefCell::default() }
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

impl Senses for World {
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
                (0x1_40ad_9b30, target as *const c_void),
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
    lock(&CALLS).clear();
    call!(0x1_40a5_1b60, (Address), memory(0x13a0));
    let theirs = std::mem::take(&mut *lock(&CALLS));
    assert_eq!(theirs.len(), 11);

    let mut world = World::new();
    facts(&world).update(&mut world);
    // Messages, the Vault Boy and the condition ask for nothing.
    let silent = [Model::Messages, Model::Perks, Model::Condition];
    let theirs: Vec<_> = theirs.into_iter().filter(|model| !silent.contains(model)).collect();
    assert_eq!(*world.asked.borrow(), theirs);
}

/// The prompt and the small list of a container have a task of their own.
#[test]
fn two_places_of_the_movie_are_left() {
    let made: Vec<_> = hud::parts::<Engine>().into_iter().map(|(place, _)| place).collect();
    let left: Vec<_> = Place::ALL.iter().filter(|place| !made.contains(place)).collect();
    assert_eq!((made.len(), left), (28, vec![&Place::Rollover, &Place::QuickContainer]));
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
    assert!(!deeds.contains(&Deed::News(Effect::RemindOfLevel)), "help is there");

    // In power armor all menus have another color, and radiation from around counts for more.
    let usual = facts.colors;
    world.present.player.wears_power_armor = true;
    facts.update(&mut world);
    assert_ne!(facts.colors.hud, usual.hud);
    assert_eq!(facts.exposure.radiation.get(), Some(&Radiation(15.0)));
}

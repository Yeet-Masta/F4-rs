//! What both sides see of the world, and what they wrote down.

use std::cell::RefCell;

use f4_ai::life::{Animation, BodyUse, Deed, Interaction, Knock, Life, Others, Person, Reset, Return, Scene, Subject};
use f4_core::random::Random;
use f4_world::ActorKey;
use slotmap::SlotMap;

/// One thing that happened, in either.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Note {
    Did(Deed),
    Played(Animation),
}

/// How many people there are: the one that it is about, the player if that is somebody else, and others.
pub const PEOPLE: usize = 6;

/// What the stand-ins answer from, and where they write.
#[derive(Clone, Debug)]
pub struct Stage {
    pub keys: [ActorKey; PEOPLE],
    /// The player, by place.
    pub player: usize,
    pub subject: Subject,
    pub scene: Scene,
    pub back: Return,
    pub reset: Reset,
    pub persons: [Person; PEOPLE],
    /// Seconds of animations that begin, by what they are for.
    pub animations: [Option<f32>; 8],
    pub random: u32,
    /// Whether the location of the scene is cleared.
    pub location_is_cleared: bool,
    /// What an animation was asked for last, until it begins.
    pub asked: Option<Animation>,
    pub notes: Vec<Note>,
}

thread_local! {
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
}

/// Lets `action` use what the stand-ins see.
pub fn stage<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    STAGE.with_borrow_mut(|stage| action(stage.as_mut().expect("a stage was set")))
}

pub fn set_stage(stage: Stage) {
    STAGE.set(Some(stage));
}

pub fn did(deed: Deed) {
    stage(|stage| stage.notes.push(Note::Did(deed)));
}

/// Where an animation is in [`Stage::animations`].
fn place(animation: Animation) -> usize {
    match animation {
        Animation::FallDown => 0,
        Animation::GetUp => 1,
        Animation::Die(_) => 2,
        Animation::DieSimply(_) => 3,
        Animation::AlmostDie => 4,
        Animation::PassOut => 5,
        Animation::ComeTo => 6,
        Animation::BeginAnew => 7,
    }
}

impl Others for Stage {
    fn act(&mut self, deed: Deed) {
        self.notes.push(Note::Did(deed));
    }

    fn animate(&mut self, animation: Animation) -> Option<f32> {
        self.notes.push(Note::Played(animation));
        self.animations[place(animation)]
    }

    fn person(&self, key: ActorKey) -> Person {
        self.persons[self.place(key)]
    }

    fn random_below(&mut self, count: u32) -> u32 {
        self.random % count
    }
}

impl Stage {
    /// A random world.
    pub fn random(random: &mut Random) -> Self {
        let mut made = SlotMap::<ActorKey, ()>::with_key();
        let keys = std::array::from_fn(|_| made.insert(()));
        let who = 0;
        let player = if chance(random, 5) { who } else { 1 };
        let mut subject = random_subject(random, keys[who], keys[player]);
        let mut scene = random_scene(random, &mut subject, &keys);
        let persons = random_persons(random, &subject, &scene, &keys);

        let mut flag = || chance(random, 3);
        let back = Return {
            is_placed_dead: flag() && flag(),
            is_placed_unconscious: flag(),
            is_disabled: flag(),
            is_cell_loaded: flag(),
            has_lost_look: flag(),
            matters_in_location: scene.matters_in_location,
            is_boss: false,
            is_unique: flag(),
        };
        // A boss of a location that is cleared matters for coming back, and of another one for dying.
        let (is_boss, location_is_cleared) = (chance(random, 2), chance(random, 2));
        scene.is_boss = is_boss && !location_is_cleared;
        let back = Return { is_boss: is_boss && location_is_cleared, ..back };

        let mut flag = || chance(random, 2);
        let body = BodyUse { is_disabled: back.is_disabled, is_for_quest: flag() && flag(), is_made: flag() };
        let reset = Reset {
            is_forced: flag() && flag(),
            respawns: flag(),
            was_seen: flag(),
            is_leveled: flag(),
            starts_here: flag(),
            back,
            body,
        };

        let animations = std::array::from_fn(|_| chance(random, 2).then(|| random.between(0.0, 8.0)));
        Self {
            keys,
            player,
            subject,
            scene,
            back,
            reset,
            persons,
            animations,
            random: random.number(),
            location_is_cleared,
            asked: None,
            notes: Vec::new(),
        }
    }

    pub fn place(&self, key: ActorKey) -> usize {
        self.keys.iter().position(|other| *other == key).expect("somebody from here")
    }

    /// How they fly, as the game has it. Who is shot down cruises, and others perch or stand.
    pub fn fly_state(&self) -> u32 {
        if self.scene.falls_from_sky { 2 } else { [0, 5][self.random as usize % 2] }
    }

    /// The game begins an animation.
    pub fn play(&mut self, animation: Animation) -> bool {
        self.asked = Some(animation);
        self.animate(animation).is_some()
    }

    /// How long the last one takes.
    pub fn seconds(&self) -> f32 {
        self.asked.and_then(|animation| self.animations[place(animation)]).unwrap_or_default()
    }
}

fn random_subject(random: &mut Random, key: ActorKey, player: ActorKey) -> Subject {
    let mut subject = Subject::new(key, player);
    let is_player = subject.is_player();
    subject.attention = attention(random);
    if is_player {
        subject.attention = Some(f4_save::actor::Attention::High);
    }
    subject.is_child = chance(random, 12);
    subject.is_companion = !is_player && chance(random, 4);
    subject.has_model = !chance(random, 4);
    subject.fights_player = chance(random, 2);
    subject.is_at_door = chance(random, 4);
    subject.is_asleep = chance(random, 4);
    subject.bleedout_health = random.between(0.0, 200.0);
    subject.is_in_dialogue_menu = chance(random, 3);
    subject.stays_in_furniture = chance(random, 3);
    subject.is_immobile = chance(random, 6);
    subject.has_ragdoll = chance(random, 2);
    subject.is_fighting = chance(random, 2);
    subject
}

/// Changes `subject` where both have to fit.
fn random_scene(random: &mut Random, subject: &mut Subject, keys: &[ActorKey; PEOPLE]) -> Scene {
    let mut scene =
        Scene { health: random.between(-50.0, 100.0), full_health: random.between(1.0, 300.0), ..Scene::default() };
    for source in [&mut scene.essential, &mut scene.protected] {
        source.by_script = chance(random, 4).then(|| chance(random, 2));
        source.by_record = chance(random, 5);
        source.by_quest = chance(random, 5);
    }
    for flag in [
        &mut scene.falls_from_sky,
        &mut scene.is_in_sky,
        &mut scene.is_aggressor,
        &mut scene.is_paralyzed,
        &mut scene.is_swimming,
        &mut scene.is_not_spared,
        &mut scene.is_interrupted,
        &mut scene.is_in_scene,
        &mut scene.has_law,
        &mut scene.is_friend,
        &mut scene.ignores_friendly_hits,
        &mut scene.shares_animation,
        &mut scene.is_busy,
        &mut scene.is_body_hidden,
        &mut scene.is_death_shown,
        &mut scene.can_be_disarmed,
        &mut scene.is_angry_with_player,
        &mut scene.matters_in_location,
        &mut scene.is_trespassing,
        &mut scene.is_body_ready,
        &mut scene.is_in_paired_animation,
        &mut scene.can_be_pushed,
        &mut scene.keeps_walker,
        &mut scene.is_death_untold,
        &mut scene.is_in_power_armor,
    ] {
        *flag = chance(random, 2);
    }
    scene.is_immortal = subject.is_player() && chance(random, 6);
    // Nobody commands those who do not think.
    scene.commander = (subject.thinks() && chance(random, 3)).then(|| keys[2]);
    scene.distance_squared = random.between(0.0, 2_000_000.0);
    // The setting that means no blow is 1 at first.
    scene.force = if chance(random, 2) { 1.0 } else { random.between(0.0, 50.0) };
    scene.hour = random.between(0.0, 5000.0);
    scene.knock = [Knock::None, Knock::Changing, Knock::Falling][random.below(3) as usize];
    // Somebody in furniture counts as seated, and may be using it.
    scene.is_seated = subject.is_asleep || chance(random, 2);
    scene.is_interacting = chance(random, 2);
    scene.interaction = chance(random, 2).then(|| {
        let other = chance(random, 2).then(|| keys[random.below(PEOPLE as u32) as usize]);
        if chance(random, 2) { Interaction::Uses(other) } else { Interaction::IsUsed(other) }
    });
    subject.is_using_furniture = scene.is_interacting && chance(random, 2);
    scene
}

fn random_persons(
    random: &mut Random,
    subject: &Subject,
    scene: &Scene,
    keys: &[ActorKey; PEOPLE],
) -> [Person; PEOPLE] {
    let person = |random: &mut Random| Person {
        is_companion: chance(random, 4),
        stands_for_player: false,
        commander: chance(random, 4).then(|| keys[random.below(PEOPLE as u32) as usize]),
        is_sneaking: chance(random, 2),
        is_known_enemy: !chance(random, 4),
        is_attacked_on_sight: chance(random, 2),
    };
    let mut persons = std::array::from_fn(|_| person(random));
    persons[0].is_companion = subject.is_companion;
    persons[0].commander = scene.commander;
    if subject.is_player() {
        persons[0].is_companion = false;
    } else {
        persons[1].is_companion = false;
    }
    if chance(random, 3) {
        persons[random.below(PEOPLE as u32) as usize].stands_for_player = true;
    }
    for person in &mut persons {
        // Nobody knows an enemy who does not fight, so all are.
        person.is_known_enemy |= !subject.is_fighting;
    }
    persons
}

/// True once in `of` times.
pub fn chance(random: &mut Random, of: u32) -> bool {
    random.below(of) == 0
}

pub fn attention(random: &mut Random) -> Option<f4_save::actor::Attention> {
    use f4_save::actor::Attention::{High, Low, MiddleHigh, MiddleLow};
    [None, Some(High), Some(High), Some(High), Some(MiddleHigh), Some(MiddleLow), Some(Low)][random.below(7) as usize]
}

/// Life that fits to how closely the game looks at somebody.
pub fn random_life(random: &mut Random, stage: &Stage) -> Life {
    use f4_ai::life::{Close, LifeState, Near, Protection};
    use f4_save::actor::Attention;

    let attention = stage.subject.attention;
    let is_near = matches!(attention, Some(Attention::High | Attention::MiddleHigh));
    let thinks = attention.is_some();
    let mut flag = |of| chance(random, of);
    let mut life = Life {
        protection: Protection { is_essential: flag(4), is_protected: flag(4) },
        is_murder: flag(3),
        is_settled: flag(6),
        died_unseen: flag(6),
        dies_in_animation: flag(6),
        is_in_bleedout_animation: flag(2),
        needs_help: flag(3),
        near: is_near.then(Near::default),
        close: (attention == Some(Attention::High)).then(Close::default),
        ..Life::default()
    };
    if let Some(near) = &mut life.near {
        near.is_kill_queued = flag(4);
        near.dies_from_bleedout = flag(3);
        near.deferral.by_script = flag(3);
    }
    if flag(3) {
        life.state = LifeState::ALL[random.below(9) as usize];
    }
    life.killer = chance(random, 2).then(|| stage.keys[random.below(PEOPLE as u32) as usize]);
    if thinks {
        life.down_seconds = random.between(-1.0, 20.0);
        life.death_hour = random.between(0.0, 100.0);
        life.damage_by_player = if chance(random, 2) { 0.0 } else { random.between(0.0, 300.0) };
    }
    if let Some(near) = &mut life.near {
        near.bleedout_rate = random.between(0.0, 10.0);
        near.health_to_get_up = random.between(0.0, 50.0);
        near.deferral.seconds = random.between(0.0, 5.0);
        if chance(random, 6) {
            near.deferral.blows = 1 + random.below(3);
        }
    }
    if let Some(close) = &mut life.close {
        close.dying_seconds = if chance(random, 8) { f32::MAX } else { random.between(-0.5, 3.0) };
        close.breath = random.between(0.0, 35.0);
        // What the game has for it counts down from 0.
        close.dead_seconds = random.between(0.0, 30.0);
    }
    life
}
